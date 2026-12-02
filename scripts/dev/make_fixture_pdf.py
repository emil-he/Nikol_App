"""Generate SYNTHETIC multi-page PDF fixtures (dev/test tooling only).

    python -I scripts/dev/make_fixture_pdf.py fixtures/

Writes:
  * finance-lecture-05.pdf - 5 text pages with roman-numeral front matter labels
    ("i", "ii", then "1".."3") so page-label handling is exercised.
  * scanned-handout.pdf    - 3 pages without a text layer (simulates a scan).
All content is invented for testing.
"""

import sys
from pathlib import Path


def pdf(pages_text, labels=True):
    objs = []

    def add(body: bytes) -> int:
        objs.append(body)
        return len(objs)

    font = add(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
    page_ids = []
    pages_id_placeholder = len(objs) + 1 + 2 * len(pages_text)  # computed below
    content_ids = []
    for lines in pages_text:
        stream = b"BT /F1 13 Tf 72 740 Td 16 TL\n"
        for ln in lines:
            esc = ln.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")
            stream += f"({esc}) Tj T*\n".encode("latin-1")
        stream += b"ET"
        if not lines:
            stream = b"0.85 g 72 400 468 300 re f"  # a grey box only: no text layer
        content_ids.append(add(b"<< /Length %d >>\nstream\n" % len(stream) + stream + b"\nendstream"))
    pages_id = len(objs) + len(pages_text) + 1
    for cid in content_ids:
        page_ids.append(add(f"<< /Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 {font} 0 R >> >> /Contents {cid} 0 R >>".encode()))
    kids = " ".join(f"{p} 0 R" for p in page_ids)
    assert add(f"<< /Type /Pages /Kids [{kids}] /Count {len(page_ids)} >>".encode()) == pages_id
    label_dict = b" /PageLabels << /Nums [0 << /S /r >> 2 << /S /D >>] >>" if labels else b""
    catalog = add(b"<< /Type /Catalog /Pages %d 0 R" % pages_id + label_dict + b" >>")
    out = bytearray(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")
    offsets = []
    for i, body in enumerate(objs, start=1):
        offsets.append(len(out))
        out += f"{i} 0 obj\n".encode() + body + b"\nendobj\n"
    xref = len(out)
    out += f"xref\n0 {len(objs) + 1}\n0000000000 65535 f \n".encode()
    for off in offsets:
        out += f"{off:010d} 00000 n \n".encode()
    out += f"trailer\n<< /Size {len(objs) + 1} /Root {catalog} 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode()
    return bytes(out)


LECTURE = [
    ["Corporate Finance - Lecture 5 (synthetic fixture)", "Contents: NPV, IRR, payback."],
    ["Learning goals", "Compare decision rules for capital budgeting."],
    ["Net present value (NPV)", "NPV discounts all future cash flows at the cost of capital.", "Accept a project when its NPV is positive.", "", "The NPV rule maximizes shareholder value."],
    ["Internal rate of return (IRR)", "IRR is the discount rate at which NPV equals zero.", "Accept when IRR exceeds the hurdle rate.", "", "IRR and NPV can conflict for mutually exclusive projects."],
    ["Payback period", "Payback counts the years until cash flows recover the investment.", "It ignores cash flows after the cutoff and the time value of money."],
]


def main(target: str) -> None:
    d = Path(target)
    d.mkdir(parents=True, exist_ok=True)
    (d / "finance-lecture-05.pdf").write_bytes(pdf(LECTURE))
    (d / "scanned-handout.pdf").write_bytes(pdf([[], [], []], labels=False))
    print("wrote fixtures to", d)


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "fixtures")
