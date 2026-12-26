// Comparação de versões para o gerador de novidades. A consulta de releases fica em Rust.
// Divide "1.6.0-beta.2" em { numbers: [1,6,0], pre: "beta.2" }.
// Aceita o prefixo "v" e ignora sufixos de build (+sha).
const parseVersion = (raw) => {
	const text = String(raw == null ? "" : raw).trim().replace(/^v/i, "").split("+")[0];
	if (!text) return null;
	const [core, ...preParts] = text.split("-");
	const numbers = core.split(".").map((part) => Number.parseInt(part, 10));
	if (numbers.length === 0 || numbers.some((n) => !Number.isFinite(n) || n < 0)) return null;
	while (numbers.length < 3) numbers.push(0);
	return { numbers: numbers.slice(0, 3), pre: preParts.length > 0 ? preParts.join("-") : null };
};

// -1 se a < b, 0 se iguais, 1 se a > b. Versão de pré-lançamento é sempre
// menor que a versão estável correspondente (1.6.0-beta < 1.6.0).
const compareVersions = (a, b) => {
	const va = parseVersion(a);
	const vb = parseVersion(b);
	if (!va || !vb) return 0;
	for (let i = 0; i < 3; i++) {
		if (va.numbers[i] !== vb.numbers[i]) return va.numbers[i] < vb.numbers[i] ? -1 : 1;
	}
	if (va.pre === vb.pre) return 0;
	if (va.pre === null) return 1;
	if (vb.pre === null) return -1;
	return va.pre < vb.pre ? -1 : 1;
};

module.exports = { parseVersion, compareVersions };
