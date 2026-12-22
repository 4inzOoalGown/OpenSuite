"""Round trip of XLSX, PPTX and ODT through the CLI, read back with openpyxl, python-pptx and LibreOffice.

python3 readers.py <opentranslate binary>
"""
import datetime
import json
import os
import re
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

import openpyxl
from openpyxl.cell.rich_text import CellRichText, TextBlock
from openpyxl.cell.text import InlineFont
from openpyxl.chart import BarChart, Reference
from openpyxl.styles import Font
from openpyxl.worksheet.table import Table
from pptx import Presentation
from pptx.util import Inches

BIN = os.path.abspath(sys.argv[1])
TMP = tempfile.TemporaryDirectory(prefix="opentranslate-readers-")
DIR = Path(TMP.name)
DATA = DIR / "data"

MT = DIR / "mt.py"
MT.write_text(
    "import sys,re\n"
    "sys.stdin.reconfigure(encoding='utf-8'); sys.stdout.reconfigure(encoding='utf-8')\n"
    "for l in sys.stdin:\n"
    "    p=re.split('(\u27e6/?[0-9]+\u27e7)', l.rstrip('\\n'))\n"
    "    print(''.join(x if x.startswith('\u27e6') else re.sub('[A-Za-z]{2,}', lambda m: '\u00e4'+m[0]+'&', x) for x in p))\n",
    encoding="utf-8",
)


def tr(s):
    return re.sub("[A-Za-z]{2,}", lambda m: "\u00e4" + m[0] + "&", s)


def ipc(cmd, **args):
    r = subprocess.run([BIN, "--data", str(DATA), "ipc", cmd, json.dumps(args)], capture_output=True, encoding="utf-8")
    j = json.loads(r.stdout)
    if "err" in j:
        raise SystemExit(f"{cmd}: {j['err']}")
    return j["ok"]


def translate(path):
    d = ipc("open_document", path=str(path), src="en", tgt="de")
    ipc("pretranslate", doc=d["id"], engine="command")
    out = path.with_name(path.stem + ".de" + path.suffix)
    ipc("export_document", doc=d["id"], path=str(out))
    none = ipc("open_document", path=str(path), src="en", tgt="de")
    same = path.with_name(path.stem + ".same" + path.suffix)
    ipc("export_document", doc=none["id"], path=str(same))
    a, b = zipfile.ZipFile(path), zipfile.ZipFile(same)
    eq([i.filename for i in a.infolist()], [i.filename for i in b.infolist()], "same entries")
    for n in a.namelist():
        eq(a.read(n), b.read(n), f"{path.name} untranslated {n}")
    c = zipfile.ZipFile(out)
    changed = [n for n in a.namelist() if a.read(n) != c.read(n)]
    return out, changed, ipc("document", id=d["id"])["segments"]


checks = 0


def eq(a, b, what):
    global checks
    checks += 1
    if a != b:
        raise SystemExit(f"FAIL {what}\n  {a!r}\n  {b!r}")


def soffice(path, to):
    subprocess.run(
        ["soffice", f"-env:UserInstallation=file://{DIR}/lo", "--headless", "--convert-to", to, "--outdir", str(DIR / "conv"), str(path)],
        check=True, capture_output=True, timeout=300,
    )
    return DIR / "conv" / (path.stem + "." + to.split(":")[0])


def make_xlsx(p):
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "Sales data"
    ws["A1"] = "Annual report"
    ws["A1"].font = Font(bold=True, color="FF0000")
    ws["A2"] = CellRichText("This is ", TextBlock(InlineFont(b=True), "bold"), " text.")
    ws["A3"] = 1234.5
    ws["A3"].number_format = "#,##0.00"
    ws["A4"] = datetime.date(2026, 12, 3)
    ws["A5"] = "=SUM(A3,1)"
    ws["A6"] = '=IF(A3>1,"Yes please","No thanks")'
    ws["A7"] = "='Second sheet'!A1"
    ws["A8"] = "Two\nlines here"
    ws["A9"] = "  Padded text "
    ws["A10"] = "Annual report"
    ws["A11"] = "12345"
    for r, row in enumerate([("Region", "Amount"), ("North side", 5), ("South side", 7)], 1):
        ws.cell(r, 4, row[0])
        ws.cell(r, 5, row[1])
    ws.add_table(Table(displayName="Sales", ref="D1:E3"))
    ch = BarChart()
    ch.add_data(Reference(ws, min_col=5, min_row=1, max_row=3), titles_from_data=True)
    ws.add_chart(ch, "G2")
    ws.merge_cells("A12:B12")
    ws["A12"] = "Merged cell"
    s2 = wb.create_sheet("Second sheet")
    s2["A1"] = "Hello world. Second sentence."
    wb.save(p)


def check_xlsx(p, out, tables=True):
    a = openpyxl.load_workbook(p, rich_text=True)
    b = openpyxl.load_workbook(out, rich_text=True)
    eq(a.sheetnames, b.sheetnames, "sheet names")
    keep = {"Sales data!D1", "Sales data!E1"} if tables else set()
    for ws in a:
        wt = b[ws.title]
        eq(ws.dimensions, wt.dimensions, "dimensions")
        eq(sorted(map(str, ws.merged_cells.ranges)), sorted(map(str, wt.merged_cells.ranges)), "merged")
        for row in ws.iter_rows():
            for c in row:
                d = wt[c.coordinate]
                eq(c.data_type, d.data_type, c.coordinate)
                eq(c.number_format, d.number_format, c.coordinate)
                eq(repr(c.font), repr(d.font), c.coordinate)
                if c.data_type == "s" and f"{ws.title}!{c.coordinate}" not in keep:
                    eq(str(d.value), tr(str(c.value)).replace("\n", " "), c.coordinate)
                    if isinstance(c.value, CellRichText):
                        eq([type(x) for x in c.value], [type(x) for x in d.value], "runs")
                        eq([x.font for x in c.value if isinstance(x, TextBlock)], [x.font for x in d.value if isinstance(x, TextBlock)], "run fonts")
                else:
                    eq(d.value, c.value, c.coordinate)
        eq(ws.tables.items(), wt.tables.items(), "tables")


def make_pptx(p):
    pr = Presentation()
    s = pr.slides.add_slide(pr.slide_layouts[1])
    s.shapes.title.text = "Quarterly results"
    tf = s.placeholders[1].text_frame
    tf.text = "Plain point"
    para = tf.add_paragraph()
    para.add_run().text = "Some "
    r = para.add_run()
    r.text = "bold"
    r.font.bold = True
    r.hyperlink.address = "https://example.org/x"
    para.add_run().text = " words."
    para.add_line_break()
    para.add_run().text = "Next line"
    s.notes_slide.notes_text_frame.text = "Remember the numbers. Speak slowly."
    s2 = pr.slides.add_slide(pr.slide_layouts[5])
    s2.shapes.title.text = "Table slide"
    t = s2.shapes.add_table(2, 2, Inches(1), Inches(2), Inches(6), Inches(1)).table
    for i, x in enumerate(["Name", "Value", "Printer model", "42"]):
        t.cell(i // 2, i % 2).text = x
    pr.save(p)


def pptx_text(p):
    out = []
    for s in Presentation(p).slides:
        frames = []
        for sh in s.shapes:
            if sh.has_text_frame:
                frames.append(sh.text_frame)
            if sh.has_table:
                frames += [c.text_frame for r in sh.table.rows for c in r.cells]
        if s.has_notes_slide:
            frames.append(s.notes_slide.notes_text_frame)
        for f in frames:
            for q in f.paragraphs:
                out.append([(r.text, r.font.bold, r.hyperlink.address) for r in q.runs])
    return out


FODT = """<?xml version="1.0" encoding="UTF-8"?>
<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.text">
<office:automatic-styles><style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style><style:page-layout style:name="pm1"><style:header-style/></style:page-layout></office:automatic-styles>
<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>Confidential header</text:p></style:header></style:master-page></office:master-styles>
<office:body><office:text>
<text:h text:outline-level="1">Annual report</text:h>
<text:p>This is <text:span text:style-name="T1">bold text</text:span> &amp; more<text:note text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>The footnote text.</text:p></text:note-body></text:note>. See <text:a xlink:type="simple" xlink:href="https://example.org/">the page</text:a><text:tab/>end<text:s text:c="3"/>here.</text:p>
<text:p>Page <text:page-number text:select-page="current">1</text:page-number> with a comment<office:annotation><dc:creator>Me</dc:creator><text:p>Private remark</text:p></office:annotation>.</text:p>
<text:list><text:list-item><text:p>First item</text:p></text:list-item><text:list-item><text:p>Second item</text:p></text:list-item></text:list>
<table:table><table:table-column/><table:table-row><table:table-cell><text:p>Table cell</text:p></table:table-cell></table:table-row></table:table>
<text:p><draw:frame svg:width="5cm" svg:height="2cm" text:anchor-type="as-char"><draw:text-box><text:p>Boxed words</text:p></draw:text-box></draw:frame></text:p>
</office:text></office:body></office:document>"""


def main():
    ipc("save_settings", settings={**ipc("settings"), "tm_first": False})
    s = ipc("settings")
    s["engines"]["command"] = {"program": sys.executable, "args": [str(MT)], "timeout_s": 60}
    ipc("save_settings", settings=s)

    x = DIR / "book.xlsx"
    make_xlsx(x)
    out, changed, segs = translate(x)
    eq(changed, ["xl/worksheets/sheet1.xml", "xl/worksheets/sheet2.xml"], "openpyxl writes inline strings")
    check_xlsx(x, out)
    eq("Region" in [g["source"] for g in segs], False, "table header kept")
    csv = soffice(out, "csv").read_text(encoding="utf-8")
    eq(tr("Annual report") in csv and "1,235.50" in csv.replace("1235.5", "1,235.50"), True, "LibreOffice reads the xlsx")
    lo = soffice(x, "xlsx:Calc MS Excel 2007 XML").rename(DIR / "lo.xlsx")
    out, changed, _ = translate(lo)
    eq(changed, ["xl/sharedStrings.xml"], "LibreOffice xlsx changed parts")
    check_xlsx(lo, out)

    p = DIR / "deck.pptx"
    make_pptx(p)
    for f in (p, None):
        f = f or soffice(p, "pptx:Impress MS PowerPoint 2007 XML").rename(DIR / "lo.pptx")
        out, changed, segs = translate(f)
        eq(all(re.match(r"ppt/(slides|notesSlides)/\w+\.xml$", n) for n in changed), True, f"pptx changed {changed}")
        a, b = pptx_text(f), pptx_text(out)
        eq(["".join(r[0] for r in q) for q in b], [tr("".join(r[0] for r in q)) for q in a], "pptx texts")
        eq([[r[1:] for r in q] for q in a], [[r[1:] for r in q] for q in b], "pptx run formats")
        eq(any(g["context"] == "slide 1 notes" for g in segs), True, "notes context")
        eq(soffice(out, "pdf").stat().st_size > 1000, True, "LibreOffice reads the pptx")

    t = DIR / "letter.fodt"
    t.write_text(FODT, encoding="utf-8")
    o = soffice(t, "odt:writer8").rename(DIR / "letter.odt")
    a = zipfile.ZipFile(o)
    out, changed, segs = translate(o)
    eq(sorted(changed), ["content.xml", "styles.xml"], "odt changed parts")
    i = zipfile.ZipFile(out).infolist()[0]
    eq((i.filename, i.compress_type), ("mimetype", zipfile.ZIP_STORED), "mimetype first and stored")
    before = soffice(o, "txt:Text (encoded):UTF8").read_text(encoding="utf-8-sig")
    after = soffice(out, "txt:Text (encoded):UTF8").read_text(encoding="utf-8-sig")
    eq(after, tr(before), "LibreOffice text of the odt")
    x = zipfile.ZipFile(out).read("content.xml").decode()
    eq("Private remark" in x, True, "comment kept")
    eq(tr("Boxed words").replace("&", "&amp;") in x and tr("The footnote text.").replace("&", "&amp;") in x, True, "box and footnote")
    eq(tr("Confidential header").replace("&", "&amp;") in zipfile.ZipFile(out).read("styles.xml").decode(), True, "header")
    count = lambda z: len(re.findall("<text:(?:span|a|note|s|tab|p|h)[ />]", z.read("content.xml").decode()))
    eq(count(a), count(zipfile.ZipFile(out)), "odt elements")
    print(f"{checks} checks passed")


main()
