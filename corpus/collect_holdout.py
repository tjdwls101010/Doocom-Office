# /// script
# requires-python = ">=3.12"
# dependencies = ["pypdf", "olefile"]
# ///
"""korea.kr 보도자료에서 처음 보는 문서 목록 corpus/holdout.toml을 만든다. 저장소 뿌리에서 부른다.

    uv run corpus/collect_holdout.py 2026-12-22 2026-12-24 --archive 보도자료_폴더

고르는 조건: 공공누리 1유형, 같은 이름의 문서와 PDF가 함께 있음, 한글이 만든 PDF, PDF의 종이 방향이 문서의 용지와 같음(다르면 한 장에 여러 쪽을 모아 찍은 것이라 쪽수의 정답이 아니다), 보호되지 않은 문서, rhwp 표본에 없는 내용, 보도자료 하나에 문서 하나. 엔진의 점수는 보지 않는다.
기간 안에 hwp가 모자라면 --archive에서 채운다. 이 폴더에는 기관/날짜_제목/ 아래에 korea.kr의 파일 ID를 적은 `.보도자료.json`이 있다. 파일은 폴더에서 가져오지 않고 주소로 받는다.
"""

import argparse
import concurrent.futures as cf
import hashlib
import html
import io
import json
import logging
import re
import subprocess
import sys
import time
import tomllib
import zipfile
import zlib
from pathlib import Path

import olefile
from pypdf import PdfReader

SITE = "https://www.korea.kr"
ROOT = Path(".tmp/holdout")
WANTED = {"hwpx": 60, "hwp": 40}
LONG_PAGES = 5
logging.disable(logging.CRITICAL)


def get(path: str) -> bytes:
    # Python의 인증서 목록으로는 이 사이트를 확인하지 못한다. 검증을 끄지 않고 시스템 신뢰 저장소를 쓰는 curl로 받는다.
    command = ["curl", "-sSfL", "-m", "120", "--retry", "3", "--retry-delay", "2", SITE + path]
    body = subprocess.run(command, capture_output=True, check=True).stdout
    time.sleep(0.3)
    return body


def read_release(news_id: str) -> dict | None:
    """텍스트를 자유롭게 쓸 수 있는(공공누리 1유형) 보도자료의 첨부 목록. 아니면 None"""
    page = get(f"/briefing/pressReleaseView.do?newsId={news_id}").decode("utf-8", "replace")
    licence = re.search(r"공공누리 제(\d)유형", page)
    if licence is None or licence[1] != "1":
        return None
    links = re.findall(r'<span><a href="(/common/download\.do\?[^"]+)">(.*?)</a>', page, re.S)
    return {"files": [(html.unescape(link), html.unescape(re.sub(r"<[^>]+>", "", name)).strip()) for link, name in links]}


def crawl(start: str, end: str) -> list[dict]:
    def listing(page: int) -> str:
        return get(f"/briefing/pressReleaseList.do?pageIndex={page}&startDate={start}&endDate={end}").decode("utf-8", "replace")

    total = int(re.search(r"총 <strong>([\d,]+)", listing(1))[1].replace(",", ""))
    with cf.ThreadPoolExecutor(3) as pool:
        ids = {i for page in pool.map(listing, range(1, total // 20 + 2)) for i in re.findall(r"newsId=(\d+)", page)}
        return [r for r in pool.map(read_release, sorted(ids, reverse=True)) if r]


def archive(folder: Path, form: str, limit: int) -> list[dict]:
    """폴더에 적힌 보도자료 중 `form` 문서와 PDF가 함께 있는 것. 한 기관의 양식에 치우치지 않게 기관마다 번갈아 최근 것부터 고른다."""
    by_office = []
    for office in sorted(p for p in folder.iterdir() if p.is_dir()):
        notes = sorted(office.glob("*/.보도자료.json"), key=lambda p: p.parent.name, reverse=True)
        records = [json.loads(note.read_text()) for note in notes]
        extensions = [{f["이름"].rpartition(".")[2].lower() for f in r["첨부"]} for r in records]
        by_office.append([r["뉴스ID"] for r, found in zip(records, extensions) if {form, "pdf"} <= found])
    longest = max(map(len, by_office), default=0)
    ids = [office[i] for i in range(longest) for office in by_office if i < len(office)]
    with cf.ThreadPoolExecutor(3) as pool:
        return [r for r in pool.map(read_release, ids[:limit]) if r]


def pair(release: dict, form: str) -> tuple[str, str] | None:
    by_name: dict[str, dict[str, str]] = {}
    for link, name in release["files"]:
        stem, _, extension = name.rpartition(".")
        by_name.setdefault(stem, {})[extension.lower()] = link
    return next(((f[form], f["pdf"]) for f in by_name.values() if form in f and "pdf" in f), None)


def hwpx_is_landscape(document: bytes) -> bool | None:
    """보호된 문서면 None"""
    with zipfile.ZipFile(io.BytesIO(document)) as package:
        if b"encryption-data" in package.read("META-INF/manifest.xml"):
            return None
        page = re.search(rb'<hp:pagePr landscape="(\w+)" width="(\d+)" height="(\d+)"', package.read("Contents/section0.xml"))
    # WIDELY가 세로로 긴 용지 그대로, NARROWLY가 돌려 쓴 용지다.
    return (int(page[2]) > int(page[3])) != (page[1] == b"NARROWLY")


def hwp_is_landscape(document: bytes) -> bool | None:
    """보호된 문서면 None"""
    file = olefile.OleFileIO(io.BytesIO(document))
    flags = file.openstream("FileHeader").read(40)[36]
    if flags & 0b110:
        return None
    data = file.openstream("BodyText/Section0").read()
    if flags & 1:
        data = zlib.decompress(data, -15)
    at = 0
    while at < len(data):
        word = int.from_bytes(data[at : at + 4], "little")
        size, at = word >> 20, at + 4
        if size == 0xFFF:
            size, at = int.from_bytes(data[at : at + 4], "little"), at + 4
        if word & 0x3FF == 73:  # HWPTAG_PAGE_DEF: 너비, 높이, 여백 7개, 속성(0번 비트가 가로)
            width, height, turned = (int.from_bytes(data[at + i : at + i + 4], "little") for i in (0, 4, 36))
            return (width > height) != bool(turned & 1)
        at += size
    raise ValueError("용지 정보가 없다")


def check(links: tuple[str, str], form: str) -> dict | None:
    document, pdf = map(get, links)
    try:
        reader = PdfReader(io.BytesIO(pdf))
        made_by_hancom = str((reader.metadata or {}).get("/Producer", "")).startswith("Hancom PDF")
        pages, first = len(reader.pages), reader.pages[0]
        turned = first.rotation % 180 != 0
        pdf_landscape = (first.mediabox.width > first.mediabox.height) != turned
        landscape = {"hwp": hwp_is_landscape, "hwpx": hwpx_is_landscape}[form](document)
    except Exception as error:  # 깨진 파일은 정답으로 쓸 수 없다
        print("버림:", links[0], error, file=sys.stderr)
        return None
    if not made_by_hancom or landscape is None or landscape != pdf_landscape:
        return None
    return {"document": document, "pdf": pdf, "links": links, "pages": pages, "sha": hashlib.sha256(document).hexdigest()}


def choose(releases: list[dict], form: str, count: int, seen: set[str], spread: bool) -> list[dict]:
    links = [found for r in releases if (found := pair(r, form))]
    if spread:  # 발행 시각순 목록에서 고르게 뽑아 기관이 섞이게 한다
        step = max(1, len(links) // (count * 2))
        links = links[::step]
    with cf.ThreadPoolExecutor(3) as pool:
        checked = [c for c in pool.map(lambda pair_: check(pair_, form), links[: count * 2]) if c]
    unique = {c["sha"]: c for c in checked if c["sha"] not in seen}
    # 짧은 문서는 쪽수가 저절로 맞기 쉬우므로 긴 문서를 먼저 절반까지 채운다.
    by_length = sorted(unique.values(), key=lambda c: c["pages"] < LONG_PAGES)
    long = [c for c in by_length if c["pages"] >= LONG_PAGES][: count // 2]
    rest = [c for c in unique.values() if all(c is not chosen for chosen in long)]
    chosen = (long + rest)[:count]
    seen.update(c["sha"] for c in chosen)
    return chosen


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("start")
    parser.add_argument("end")
    parser.add_argument("--archive", type=Path)
    args = parser.parse_args()

    seen = {hashlib.sha256(p.read_bytes()).hexdigest() for p in Path(".tmp/MY/hancom/rhwp/samples").rglob("*.hwp*") if p.is_file()}
    seen |= {d["sha256"] for d in tomllib.loads(Path("corpus/dev.toml").read_text())["document"]}
    recent = crawl(args.start, args.end)
    chosen = {"hwp": choose(recent, "hwp", WANTED["hwp"], seen, spread=False)}
    missing = WANTED["hwp"] - len(chosen["hwp"])
    if missing and args.archive:
        chosen["hwp"] += choose(archive(args.archive, "hwp", missing * 4), "hwp", missing, seen, spread=False)
    used = {c["links"][1] for c in chosen["hwp"]}
    others = [r for r in recent if not any(link in used for link, _ in r["files"])]
    chosen["hwpx"] = choose(others, "hwpx", WANTED["hwpx"], seen, spread=True)

    short = {form: len(found) for form, found in chosen.items() if len(found) < WANTED[form]}
    if short:
        sys.exit(f"조건에 맞는 문서가 모자란다: {short}, 필요한 수 {WANTED}. 기간을 넓힌다")
    lines = [f'root = "{ROOT}"']
    for form in ("hwpx", "hwp"):
        for c in sorted(chosen[form], key=lambda c: c["sha"]):
            name = f"files/{c['sha'][:12]}"
            for suffix, body in ((form, c["document"]), ("pdf", c["pdf"])):
                (ROOT / name).parent.mkdir(parents=True, exist_ok=True)
                (ROOT / f"{name}.{suffix}").write_bytes(body)
            pdf_sha = hashlib.sha256(c["pdf"]).hexdigest()
            fields = {"path": f"{name}.{form}", "sha256": c["sha"], "pdf": f"{name}.pdf", "pdf_sha256": pdf_sha, "format": form, "protection": "none"}
            fields |= {"url": SITE + c["links"][0], "pdf_url": SITE + c["links"][1]}
            lines += ["", "[[document]]", *(f'{key} = "{value}"' for key, value in fields.items())]
        print(form, len(chosen[form]), f"{LONG_PAGES}쪽 이상", sum(c["pages"] >= LONG_PAGES for c in chosen[form]), file=sys.stderr)
    Path("corpus/holdout.toml").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
