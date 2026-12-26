"""Verifica o coletor sem precisar de uma sessão do aplicativo."""
import datetime
import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

path = Path(__file__).resolve().parents[1] / "scripts" / "medir-macos.py"
spec = importlib.util.spec_from_file_location("medir_macos", path)
collector = importlib.util.module_from_spec(spec)
spec.loader.exec_module(collector)


class Measurements(unittest.TestCase):
    def test_unique_processes_and_largest_page(self):
        domain = """creator = multichat [21]
            21 0 principal
            22 0 com.apple.WebKit.WebContent.1
            22 0 com.apple.WebKit.WebContent.1
            23 0 com.apple.WebKit.WebContent.2
            24 0 com.apple.WebKit.GPU.1
            25 0 com.apple.WebKit.Networking.1
            26 0 outro
            27 0 encerrado
        """
        sizes = {21: 40, 22: 20, 23: 50, 24: 15, 25: 3, 26: 1}
        with patch.object(collector.subprocess, "check_output", return_value=domain), \
                patch.object(collector, "footprint", side_effect=sizes.get):
            self.assertEqual(collector.measure(21), [129, 40, 70, 50, 15, 3, 1])

    def test_unrelated_process_group_rejected(self):
        with patch.object(collector.subprocess, "check_output", return_value="creator = another [22]"):
            with self.assertRaises(SystemExit):
                collector.measure(21)

    def test_windows_across_midnight_and_sleep_gap(self):
        start = datetime.datetime(2026, 12, 25, 23, 58)
        samples = [(start + datetime.timedelta(minutes=t), [value, 10, value - 20, 30, 6, 3, 1])
                   for t, value in [(0, 500), (1, 100), (4, 102), (5, 180), (30, 95)]]
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "resumo.md"
            collector.write_summary(target, samples[:2], "Em andamento")
            collector.write_summary(target, samples, "Concluída")
            report = target.read_text(encoding="utf-8")
        self.assertIn("Concluída", report)
        self.assertIn("26/12 00:28:00", report)
        self.assertIn("| 5 min | 3 | 102,0 | 82,0 | 30,0 | 6,0 | 10,0 |", report)
        self.assertNotIn("| 15 min |", report)
        self.assertIn("| 30 min | 1 | 95,0 |", report)
        self.assertNotIn("| 60 min |", report)


if __name__ == "__main__":
    unittest.main()
