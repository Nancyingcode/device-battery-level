"""CLI regression checks for report extraction and source preservation."""

import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from docx import Document
from docx.oxml import OxmlElement

TOOLS = Path(__file__).resolve().parent


class ReportDumpTests(unittest.TestCase):
    def setUp(self):
        # Restricted Windows sessions may not permit file access in the system
        # temp directory; keep disposable fixtures inside the workspace.
        scratch = (TOOLS.parent / 'target' / 'report-tool-tests').resolve()
        scratch.relative_to(TOOLS.parent)
        scratch.mkdir(parents=True, exist_ok=True)
        self.temp = tempfile.TemporaryDirectory(dir=scratch)
        self.addCleanup(self.temp.cleanup)
        self.directory = Path(self.temp.name)
        self.source = self.directory / '中文报告.docx'
        document = Document()
        document.core_properties.title = 'K02BS 电量核对'
        document.add_paragraph('首段：中文与 emoji 🎧')
        document.add_paragraph('')
        table = document.add_table(rows=1, cols=2)
        table.cell(0, 0).text = '蓝牙\n电量'
        table.cell(0, 1).text = '50%'
        document.add_paragraph('表格后的正文')
        document.sections[0].header.paragraphs[0].text = '中文页眉'
        document.sections[0].footer.paragraphs[0].text = '中文页脚'
        for tag in ('w:ins', 'w:del', 'w:commentReference'):
            document.element.body.append(OxmlElement(tag))
        document.save(self.source)
        self.source_hash = hashlib.sha256(self.source.read_bytes()).digest()

    def run_cli(self, *args, script='report_dump.py', no_site=False):
        command = [sys.executable, '-B']
        if no_site:
            command.append('-S')
        command.append(str(TOOLS / script))
        command.extend(str(arg) for arg in args)
        environment = os.environ.copy()
        environment['PYTHONIOENCODING'] = 'ascii'
        return subprocess.run(
            command, capture_output=True, env=environment, check=False,
        )

    def assert_cli_error(self, result, message=None):
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertNotIn(b'Traceback', result.stderr)
        if message is not None:
            self.assertIn(message.encode(), result.stderr)

    def assert_source_unchanged(self):
        self.assertEqual(
            hashlib.sha256(self.source.read_bytes()).digest(), self.source_hash,
        )

    def test_both_entry_points_export_the_same_unicode_report(self):
        console = self.run_cli(self.source, script='dump_k02bs_report.py')
        self.assertEqual(console.returncode, 0, console.stderr)
        text = console.stdout.decode('utf-8')
        self.assertIn('首段：中文与 emoji 🎧', text)
        self.assertIn("title: 'K02BS 电量核对'", text)
        self.assertIn('paragraphs=3 tables=1 sections=1', text)
        self.assertIn('r00 | 蓝牙 电量 | 50%', text)
        self.assertIn('中文页眉', text)
        self.assertIn('中文页脚', text)
        self.assertIn('ins=1 del=1 comments_ref=1', text)
        self.assertLess(text.index('首段'), text.index('[table 0]'))
        self.assertLess(text.index('[table 0]'), text.index('表格后的正文'))

        output = self.directory / '导出.txt'
        exported = self.run_cli(self.source, output)
        self.assertEqual(exported.returncode, 0, exported.stderr)
        self.assertEqual(output.read_bytes(), console.stdout)
        self.assert_source_unchanged()

    def test_missing_arguments_and_sources_have_readable_errors(self):
        for args in [(), (self.directory / 'missing.docx',), (self.directory,)]:
            with self.subTest(args=args):
                self.assert_cli_error(self.run_cli(*args))

    def test_source_and_relative_alias_are_never_overwritten(self):
        alias = self.directory / '..' / self.directory.name / self.source.name
        for target in [self.source, alias]:
            with self.subTest(target=target):
                self.assert_cli_error(
                    self.run_cli(self.source, target, '--force'),
                    'Output must not refer to the source',
                )
                self.assert_source_unchanged()

    def test_hard_link_to_source_is_never_overwritten(self):
        alias = self.directory / 'alias.txt'
        try:
            os.link(self.source, alias)
        except OSError as error:
            self.skipTest(f'Filesystem cannot create hard links: {error}')
        self.assert_cli_error(
            self.run_cli(self.source, alias, '--force'),
            'Output must not refer to the source',
        )
        self.assert_source_unchanged()

    def test_existing_text_output_requires_explicit_force(self):
        output = self.directory / 'report.txt'
        output.write_bytes(b'previous report')
        self.assert_cli_error(self.run_cli(self.source, output), 'use --force')
        self.assertEqual(output.read_bytes(), b'previous report')
        result = self.run_cli(self.source, output, '--force')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('中文', output.read_text(encoding='utf-8'))
        self.assert_source_unchanged()

    def test_other_docx_files_are_not_valid_output_targets(self):
        other = self.directory / 'other.docx'
        other.write_bytes(b'preserve this file')
        self.assert_cli_error(
            self.run_cli(self.source, other, '--force'), 'not a DOCX file',
        )
        self.assertEqual(other.read_bytes(), b'preserve this file')

    def test_invalid_docx_does_not_truncate_existing_output(self):
        broken = self.directory / 'broken.docx'
        broken.write_bytes(b'not a DOCX package')
        output = self.directory / 'report.txt'
        output.write_bytes(b'preserve previous report')
        self.assert_cli_error(
            self.run_cli(broken, output, '--force'), 'Cannot read DOCX',
        )
        self.assertEqual(output.read_bytes(), b'preserve previous report')

    def test_help_and_missing_dependency_errors_without_site_packages(self):
        for script in ['report_dump.py', 'dump_k02bs_report.py']:
            with self.subTest(script=script):
                help_result = self.run_cli('--help', script=script, no_site=True)
                self.assertEqual(help_result.returncode, 0, help_result.stderr)
                self.assertIn(b'--force', help_result.stdout)
                self.assert_cli_error(
                    self.run_cli(self.source, script=script, no_site=True),
                    'python -m pip install python-docx',
                )


if __name__ == '__main__':
    unittest.main()
