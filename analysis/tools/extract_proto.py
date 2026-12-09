#!/usr/bin/env python3
"""
Wyciąga zserializowane FileDescriptorProto (schematy protobuf wkompilowane przez protoc
w kod C++) z plików binarnych i zapisuje je jako pliki .proto.

Użycie: extract_proto.py <katalog_wyjściowy> <plik_binarny>...

Zasada: protoc osadza w binarce bajty FileDescriptorProto zaczynające się od pola 1
(name, tag 0x0A) z nazwą kończącą się na ".proto". Szukamy takich nazw, cofamy się do
tagu i przechodzimy format wire, dopóki napotykamy poprawne pola FileDescriptorProto.
"""
import os
import re
import sys

from google.protobuf import descriptor_pb2

FDP = descriptor_pb2.FieldDescriptorProto
TYPY = {
    FDP.TYPE_DOUBLE: "double", FDP.TYPE_FLOAT: "float", FDP.TYPE_INT64: "int64",
    FDP.TYPE_UINT64: "uint64", FDP.TYPE_INT32: "int32", FDP.TYPE_FIXED64: "fixed64",
    FDP.TYPE_FIXED32: "fixed32", FDP.TYPE_BOOL: "bool", FDP.TYPE_STRING: "string",
    FDP.TYPE_BYTES: "bytes", FDP.TYPE_UINT32: "uint32", FDP.TYPE_SFIXED32: "sfixed32",
    FDP.TYPE_SFIXED64: "sfixed64", FDP.TYPE_SINT32: "sint32", FDP.TYPE_SINT64: "sint64",
}
ETYKIETY = {FDP.LABEL_OPTIONAL: "optional", FDP.LABEL_REQUIRED: "required", FDP.LABEL_REPEATED: "repeated"}
# pola FileDescriptorProto: numer -> typ wire
POLA_FDP = {1: 2, 2: 2, 3: 2, 4: 2, 5: 2, 6: 2, 7: 2, 8: 2, 9: 2, 10: 0, 11: 0, 12: 2, 14: 0}


def varint(b, i):
    w = s = 0
    while True:
        if i >= len(b):
            raise ValueError
        c = b[i]
        i += 1
        w |= (c & 0x7F) << s
        s += 7
        if not c & 0x80:
            return w, i
        if s > 63:
            raise ValueError


def koniec_fdp(b, start):
    i = start
    widziane = 0
    while i < len(b):
        try:
            tag, j = varint(b, i)
        except ValueError:
            break
        pole, wt = tag >> 3, tag & 7
        if pole not in POLA_FDP or POLA_FDP[pole] != wt:
            break
        if pole == 1 and widziane:
            break  # następny deskryptor
        if wt == 0:
            try:
                _, j = varint(b, j)
            except ValueError:
                break
        else:
            try:
                n, j = varint(b, j)
            except ValueError:
                break
            j += n
            if j > len(b):
                break
        i = j
        widziane += 1
    return i


def znajdz(b):
    wyniki = {}
    for m in re.finditer(rb"[A-Za-z0-9_./-]{1,200}\.proto", b):
        nazwa = m.group(0)
        n = len(nazwa)
        s = m.start()
        # tag 0x0A + varint długości (1 lub 2 bajty) tuż przed nazwą
        for dl in (1, 2):
            p = s - 1 - dl
            if p < 0 or b[p] != 0x0A:
                continue
            try:
                v, k = varint(b, p + 1)
            except ValueError:
                continue
            if v != n or k != s:
                continue
            e = koniec_fdp(b, p)
            fd = descriptor_pb2.FileDescriptorProto()
            try:
                fd.ParseFromString(b[p:e])
            except Exception:  # noqa: BLE001
                continue
            if fd.name and (fd.message_type or fd.enum_type or fd.service):
                stary = wyniki.get(fd.name)
                if stary is None or len(stary.SerializeToString()) < e - p:
                    wyniki[fd.name] = fd
    return wyniki


def nazwa_typu(f, pakiet):
    if f.type in (FDP.TYPE_MESSAGE, FDP.TYPE_ENUM, FDP.TYPE_GROUP):
        t = f.type_name
        if pakiet and t.startswith("." + pakiet + "."):
            return t[len(pakiet) + 2:]
        return t.lstrip(".")
    return TYPY.get(f.type, f"?{f.type}")


def enum_txt(e, w):
    o = [f"{w}enum {e.name} {{"]
    for v in e.value:
        o.append(f"{w}  {v.name} = {v.number};")
    o.append(f"{w}}}")
    return o


def msg_txt(m, w, pakiet, proto3):
    o = [f"{w}message {m.name} {{"]
    mapy = {n.name for n in m.nested_type if n.options.map_entry}
    for e in m.enum_type:
        o += enum_txt(e, w + "  ")
    for n in m.nested_type:
        if n.options.map_entry:
            continue
        o += msg_txt(n, w + "  ", pakiet, proto3)
    jedno = {}
    for f in m.field:
        if f.HasField("oneof_index") and not f.proto3_optional:
            jedno.setdefault(f.oneof_index, []).append(f)
    zrobione = set()
    for f in m.field:
        if f.HasField("oneof_index") and not f.proto3_optional:
            idx = f.oneof_index
            if idx in zrobione:
                continue
            zrobione.add(idx)
            o.append(f"{w}  oneof {m.oneof_decl[idx].name} {{")
            for g in jedno[idx]:
                o.append(f"{w}    {nazwa_typu(g, pakiet)} {g.name} = {g.number};")
            o.append(f"{w}  }}")
            continue
        t = nazwa_typu(f, pakiet)
        krotka = t.rsplit(".", 1)[-1]
        if f.label == FDP.LABEL_REPEATED and krotka in mapy:
            ent = next(n for n in m.nested_type if n.name == krotka)
            k = nazwa_typu(ent.field[0], pakiet)
            v = nazwa_typu(ent.field[1], pakiet)
            o.append(f"{w}  map<{k}, {v}> {f.name} = {f.number};")
            continue
        et = ETYKIETY[f.label]
        if proto3 and f.label == FDP.LABEL_OPTIONAL and not f.proto3_optional:
            et = ""
        dom = f" [default = {f.default_value}]" if f.default_value else ""
        o.append(f"{w}  {(et + ' ') if et else ''}{t} {f.name} = {f.number}{dom};")
    o.append(f"{w}}}")
    return o


def proto_txt(fd, zrodlo):
    proto3 = fd.syntax == "proto3"
    o = [f"// Odtworzone z: {zrodlo}", f'syntax = "{fd.syntax or "proto2"}";']
    if fd.package:
        o.append(f"package {fd.package};")
    for d in fd.dependency:
        o.append(f'import "{d}";')
    o.append("")
    for e in fd.enum_type:
        o += enum_txt(e, "")
        o.append("")
    for m in fd.message_type:
        o += msg_txt(m, "", fd.package, proto3)
        o.append("")
    for s in fd.service:
        o.append(f"service {s.name} {{")
        for r in s.method:
            o.append(f"  rpc {r.name} ({r.input_type.lstrip('.')}) returns ({r.output_type.lstrip('.')});")
        o.append("}")
    return "\n".join(o) + "\n"


def main():
    wyj = sys.argv[1]
    os.makedirs(wyj, exist_ok=True)
    indeks = {}
    for sciezka in sys.argv[2:]:
        with open(sciezka, "rb") as f:
            b = f.read()
        znal = znajdz(b)
        for nazwa, fd in sorted(znal.items()):
            if nazwa.startswith("google/protobuf/"):
                continue
            cel = os.path.join(wyj, nazwa)
            os.makedirs(os.path.dirname(cel) or wyj, exist_ok=True)
            with open(cel, "w", encoding="utf-8") as f:
                f.write(proto_txt(fd, os.path.basename(sciezka)))
            indeks.setdefault(nazwa, []).append(os.path.basename(sciezka))
        print(f"{os.path.basename(sciezka)}: {len([n for n in znal if not n.startswith('google/')])} plików .proto")
    with open(os.path.join(wyj, "INDEKS.txt"), "w", encoding="utf-8") as f:
        for n, z in sorted(indeks.items()):
            f.write(f"{n}\t{', '.join(z)}\n")


if __name__ == "__main__":
    main()
