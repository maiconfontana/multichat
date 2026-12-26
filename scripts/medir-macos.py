"""Amostragem local de ri_phys_footprint do MultiChat Tauri e de seus auxiliares."""
import argparse
import csv
import ctypes
import datetime
import re
from statistics import median
import subprocess
import sys
import tempfile
import time
from pathlib import Path

def fail(message):
    raise SystemExit(message)

def find_app():
    programs = subprocess.check_output(["ps", "-axo", "pid=,comm="], text=True)
    directory = Path(__file__).resolve().parents[1]
    if directory.name != "dist":
        directory = directory / "dist"
    path = directory / "MultiChat.app/Contents/MacOS/multichat"
    apps = [int(s.split(None, 1)[0]) for s in programs.splitlines()
            if s.strip().endswith(" " + str(path))]
    if len(apps) != 1:
        fail("Abra a cópia de dist/MultiChat.app ou indique o PID com --pid.")
    return apps[0]

def footprint(pid):
    # rusage_info_v0, sys/resource.h
    data = (ctypes.c_uint64 * 12)()
    if lib.proc_pid_rusage(pid, 0, ctypes.byref(data)) != 0:
        return None
    return data[9] / 1048576

def measure(pid):
    domain = subprocess.check_output(["launchctl", "print", f"pid/{pid}"], text=True)
    if not re.search(r"creator = .+\[" + str(pid) + r"\]", domain):
        fail("O processo não tem domínio de lançamento próprio.")
    services = re.findall(r"^\s*([1-9]\d*)\s+[-\d]+\s+(\S+)", domain, re.M)
    primary = footprint(pid)
    if primary is None:
        fail("O aplicativo encerrou ou está indisponível.")
    procs = {pid: ("principal", primary)}
    for ident, name in services:
        child = int(ident)
        size = footprint(child)
        if size is None or child in procs:
            continue
        category = name.split(".")[3] if name.startswith("com.apple.WebKit.") else "xpc"
        procs[child] = (category, size)
    contents = [s for k, s in procs.values() if k == "WebContent"]
    return [sum(s for _, s in procs.values()), primary, sum(contents), max(contents, default=0),
            sum(s for k, s in procs.values() if k == "GPU"),
            sum(s for k, s in procs.values() if k == "Networking"),
            sum(s for k, s in procs.values() if k not in ["principal", "WebContent", "GPU", "Networking"])]

def summary(samples, status):
    start = samples[0][0]
    end = samples[-1][0]
    lines = [
        "# MultiChat · acompanhamento de memória no Mac",
        "",
        f"**{status}** · {len(samples)} leituras de {start:%d/%m %H:%M:%S} a {end:%d/%m %H:%M:%S}.",
        "",
        "Medianas em MiB nos cinco minutos anteriores a cada marco. O total inclui todos os auxiliares. "
        "O maior processo de conteúdo já faz parte da coluna Web. Mudanças de conta, hibernação, "
        "vídeos e visibilidade da janela alteram os valores. O coletor não lê conversas nem impede o repouso.",
        "",
        "| Marco | Leituras | Total | Web | Maior página | GPU | Principal |",
        "|---|---:|---:|---:|---:|---:|---:|",
    ]
    for minutes in (5, 15, 30, 60, 120, 240, 480, None):
        point = start + datetime.timedelta(minutes=minutes) if minutes else end
        if point > end:
            continue
        block = [v for t, v in samples if 0 <= (point - t).total_seconds() < 300]
        if not block:
            continue
        label = f"{minutes} min" if minutes else "Últimas leituras"
        values = [f"{median(v[i] for v in block):.1f}".replace(".", ",") for i in (0,2,3,4,1)]
        lines.append(f"| {label} | {len(block)} | " + " | ".join(values) + " |")
    return "\n".join(lines) + "\n"

def write_summary(target, samples, status):
    with tempfile.NamedTemporaryFile('w', encoding='utf-8', dir=target.parent, delete=False) as tmp:
        tmp.write(summary(samples, status))
    Path(tmp.name).replace(target)

if __name__ == "__main__":
    if sys.platform != "darwin":
        fail("Disponível no macOS.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pid", type=int, help="Processo principal do aplicativo")
    parser.add_argument("--amostras", type=int, default=120)
    parser.add_argument("--intervalo", type=float, default=10, help="Segundos entre amostras")
    parser.add_argument("--resumo", type=Path, help="Atualiza um resumo Markdown até o final da coleta")
    args = parser.parse_args()
    if args.amostras < 1 or not (0.1 <= args.intervalo <= 86400):
        fail("Use pelo menos uma amostra e um intervalo entre 0,1 e 86400 segundos.")
    pid = args.pid or find_app()
    process = subprocess.check_output(["ps", "-p", str(pid), "-o", "comm="], text=True).strip()
    if not process.endswith("/Contents/MacOS/multichat"):
        fail("O PID indicado não é do MultiChat Tauri.")
    lib = ctypes.CDLL("/usr/lib/libproc.dylib")
    output = csv.writer(sys.stdout, delimiter=";")
    output.writerow(["hora_local", "total_MiB", "principal_MiB", "conteudo_MiB",
                     "maior_conteudo_MiB", "gpu_MiB", "rede_MiB", "outros_xpc_MiB"])
    samples = []
    status = "Interrompida"
    try:
        for i in range(args.amostras):
            if i:
                time.sleep(args.intervalo)
            now = datetime.datetime.now()
            values = measure(pid)
            output.writerow([now.strftime("%H:%M:%S"), *(f"{v:.2f}".replace(".", ",") for v in values)])
            sys.stdout.flush()
            if args.resumo:
                samples.append((now, values))
                write_summary(args.resumo, samples, "Coleta em andamento")
        status = "Concluída"
    finally:
        if args.resumo and samples:
            write_summary(args.resumo, samples, status)
