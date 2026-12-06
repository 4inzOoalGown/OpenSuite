# Bild- und Word-Testdateien (braucht Pillow). Ergänzt tests/make-fixtures.mjs.
from PIL import Image, ImageDraw
import zipfile
D = 'tests/fixtures/'
im = Image.new('RGBA', (400, 300), (255, 255, 255, 255)); d = ImageDraw.Draw(im)
d.rectangle([40, 40, 360, 260], outline=(0, 0, 0), width=6); d.line([40, 150, 360, 150], fill=(0, 0, 0), width=6); d.ellipse([150, 60, 250, 130], outline=(0, 0, 0), width=5)
im.save(D + 'skizze.png')
ph = Image.new('RGB', (1200, 800))
for x in range(1200):
    for y in range(0, 800, 4): ph.putpixel((x, y), (x % 256, y % 256, 128))
ph.save(D + 'foto.jpg', quality=90)
t = Image.new('RGBA', (64, 64), (0, 0, 0, 0)); ImageDraw.Draw(t).ellipse([4, 4, 60, 60], fill=(200, 80, 20, 255)); t.save(D + 'icon.png'); t.save(D + 'scan.tif')
doc = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Offerte Elektro</w:t></w:r></w:p><w:p><w:r><w:t>Sehr geehrte Damen und Herren, wir offerieren Ihnen gerne die Installation.</w:t></w:r></w:p><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Total: CHF 1\'250.–</w:t></w:r></w:p></w:body></w:document>'
ct = '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>'
rels = '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>'
with zipfile.ZipFile(D + 'offerte.docx', 'w') as z:
    z.writestr('[Content_Types].xml', ct); z.writestr('_rels/.rels', rels); z.writestr('word/document.xml', doc)
print('ok')
