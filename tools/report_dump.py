"""Inspect DOCX reports on stdout or export them to a UTF-8 text file."""

import argparse
from pathlib import Path
import sys
from zipfile import BadZipFile

CORE_FIELDS = (
    'title',
    'subject',
    'author',
    'last_modified_by',
    'created',
    'modified',
    'revision',
    'category',
    'keywords',
    'comments',
    'content_status',
    'identifier',
    'language',
    'version',
)


class ReportError(Exception):
    """An unavailable dependency or unreadable DOCX report."""


def read_report(source: Path) -> str:
    # Keep --help available without the optional tools dependency; the Rust
    # application does not require python-docx.
    try:
        from docx import Document
        from docx.opc.exceptions import PackageNotFoundError
        from docx.oxml.ns import qn
        from docx.text.paragraph import Paragraph
        from lxml.etree import XMLSyntaxError
    except ImportError as error:
        raise ReportError(
            'Missing python-docx dependency; install it with: '
            'python -m pip install python-docx'
        ) from error

    try:
        document = Document(str(source))
    except (
        OSError, BadZipFile, KeyError, ValueError, PackageNotFoundError, XMLSyntaxError,
    ) as error:
        raise ReportError(f'Cannot read DOCX {source}: {error}') from error

    lines = ['=== core properties ===']
    add = lines.append

    props = document.core_properties
    for name in CORE_FIELDS:
        try:
            value = getattr(props, name)
        except (AttributeError, TypeError, ValueError) as error:
            value = f'<unreadable: {type(error).__name__}>'
        add(f'  {name}: {value!r}')

    add('')
    add('=== structure ===')
    blocks = list(document.iter_inner_content())
    styles = {}
    for block in blocks:
        if isinstance(block, Paragraph):
            name = block.style.name if block.style is not None else '<none>'
            styles[name] = styles.get(name, 0) + 1
    paragraphs = sum(styles.values())
    add(
        f'  paragraphs={paragraphs} tables={len(blocks) - paragraphs} '
        f'sections={len(document.sections)}'
    )
    add(f'  inline_shapes={len(document.inline_shapes)}')
    add('  styles used: ' + ', '.join(f'{k}={v}' for k, v in sorted(styles.items())))

    images = [
        part.partname
        for part in document.part.package.parts
        if part.content_type.startswith('image/')
    ]
    add(f'  package images={len(images)}: ' + ', '.join(str(p) for p in images))

    hyperlinks = [
        rel.target_ref
        for rel in document.part.rels.values()
        if rel.reltype.endswith('/hyperlink')
    ]
    add(f'  hyperlinks={len(hyperlinks)}: ' + ', '.join(hyperlinks))

    revisions = {
        name: sum(1 for _ in document.element.iter(qn(f'w:{name}')))
        for name in ('ins', 'del', 'commentReference')
    }
    add(
        '  tracked changes: '
        f"ins={revisions['ins']} del={revisions['del']} "
        f"comments_ref={revisions['commentReference']}"
    )

    add('')
    add('=== body ===')
    paragraph_index = 0
    table_index = 0
    for block in blocks:
        if isinstance(block, Paragraph):
            text = block.text
            if not text.strip():
                continue
            style = block.style.name if block.style is not None else '<none>'
            add(f'[p{paragraph_index:03d}] ({style}) {text}')
            paragraph_index += 1
        else:
            add(f'[table {table_index}] rows={len(block.rows)} cols={len(block.columns)}')
            for row_number, row in enumerate(block.rows):
                cells = [' '.join(cell.text.split()) for cell in row.cells]
                add(f'  r{row_number:02d} | ' + ' | '.join(cells))
            table_index += 1

    add('')
    add('=== sections ===')
    for index, section in enumerate(document.sections):
        add(
            f'  s{index}: page {section.page_width}x{section.page_height} '
            f'margins L{section.left_margin} R{section.right_margin} '
            f'T{section.top_margin} B{section.bottom_margin}'
        )
        for name in ('header', 'footer'):
            part = getattr(section, name)
            texts = [p.text.strip() for p in part.paragraphs if p.text.strip()]
            if texts:
                add(f'    {name}: {texts}')

    return '\n'.join(lines) + '\n'


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(
        description='Inspect DOCX reports as UTF-8 text without modifying the source.',
    )
    parser.add_argument('source', type=Path, help='DOCX report to inspect')
    parser.add_argument(
        'output', type=Path, nargs='?', help='output text file (default: stdout)',
    )
    parser.add_argument(
        '--force', action='store_true', help='overwrite an existing output text file',
    )
    args = parser.parse_args(argv)
    try:
        source = args.source.resolve(strict=True)
        if not source.is_file():
            parser.error(f'Source is not a file: {source}')
        if args.output is not None:
            output = args.output.resolve()
            is_source = output == source
            output_exists = output.exists()
            if output_exists:
                is_source = is_source or output.samefile(source)
            if is_source:
                parser.error('Output must not refer to the source DOCX, even with --force.')
            if output.suffix.lower() == '.docx':
                parser.error('Output must be a text file, not a DOCX file.')
            if output_exists and not args.force:
                parser.error('Output already exists; use --force to overwrite it.')

        report = read_report(source)
        if args.output is None:
            # Windows pipes inherit a legacy encoding unless it is explicit;
            # emit UTF-8 so Chinese and emoji survive redirection unchanged.
            if hasattr(sys.stdout, 'reconfigure'):
                sys.stdout.reconfigure(encoding='utf-8', newline='\n')
            sys.stdout.write(report)
        else:
            mode = 'w' if args.force else 'x'
            with output.open(mode, encoding='utf-8', newline='\n') as handle:
                handle.write(report)
    except (OSError, ReportError) as error:
        parser.error(str(error))
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
