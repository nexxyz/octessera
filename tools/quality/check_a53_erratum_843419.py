#!/usr/bin/env python3
"""Fail when an AArch64 ELF still holds an unpatched Cortex-A53 erratum 843419 sequence.

The sequence is the one lld's --fix-cortex-a53-843419 patches:
1. an ADRP writing Rn, at a page offset of 0xff8 or 0xffc;
2. a single-register load/store, an STP/STNP, or an ST1 that does not write Rn;
3. optionally one instruction that is not a branch;
4. a load/store (unsigned immediate) whose base register is Rn.

Where it differs from lld: vector loads and PRFM count as instruction 2 (stricter);
an STXR status register, an LDXP Rt2 and LSE atomics are not treated as instruction 2.
Otherwise a hit on an lld-linked binary is a real lld gap.
"""

import struct
import sys

SHT_PROGBITS = 1
SHF_EXECINSTR = 0x4
EM_AARCH64 = 183
SINGLE_REGISTER_FORMS = (0x38000000, 0x38000400, 0x38000800, 0x38000C00, 0x38200800)
WRITEBACK_SINGLE_FORMS = (0x38000400, 0x38000C00)
ST1_MULTIPLE_OPCODES = (0x2, 0x6, 0x7, 0xA)
ST1_SINGLE_OPCODES = (0x0, 0x2, 0x4)


def rt(instr):
    return instr & 0x1F


def rn(instr):
    return (instr >> 5) & 0x1F


def is_adrp(instr):
    return (instr & 0x9F000000) == 0x90000000


def is_unsigned_immediate(instr):
    return (instr & 0x3B000000) == 0x39000000


def is_single_register(instr):
    return is_unsigned_immediate(instr) or (instr & 0x3B200C00) in SINGLE_REGISTER_FORMS


def is_exclusive(instr):
    return (instr & 0x3F000000) == 0x08000000


def is_load_literal(instr):
    return (instr & 0x3B000000) == 0x18000000


def is_store_pair(instr):
    return (instr & 0x3A400000) == 0x28000000


def is_st1(instr):
    if (instr & 0xBFFF0000) == 0x0C000000 or (instr & 0xBFE00000) == 0x0C800000:
        return (instr >> 12) & 0xF in ST1_MULTIPLE_OPCODES
    if (instr & 0xBFFF0000) == 0x0D000000 or (instr & 0xBFE00000) == 0x0D800000:
        return (instr >> 13) & 0x7 in ST1_SINGLE_OPCODES
    return False


def has_writeback(instr):
    if is_single_register(instr):
        return (instr & 0x3B200C00) in WRITEBACK_SINGLE_FORMS
    if is_store_pair(instr):
        return (instr >> 23) & 0x3 in (1, 3)
    return (instr & 0xBFE00000) in (0x0C800000, 0x0D800000)


def loads_general_register(instr, reg):
    if instr & 0x04000000:
        return False
    if is_single_register(instr):
        size, opc = instr >> 30, (instr >> 22) & 0x3
        return opc != 0 and not (size == 3 and opc == 2) and rt(instr) == reg
    if is_load_literal(instr):
        return instr >> 30 != 3 and rt(instr) == reg
    if is_exclusive(instr):
        if instr & 0x00400000:
            return rt(instr) == reg or (bool(instr & 0x00200000) and (instr >> 10) & 0x1F == reg)
        return not instr & 0x00800000 and (instr >> 16) & 0x1F == reg
    return False


def is_erratum_second(instr, reg):
    if (instr & 0x0A000000) != 0x08000000:
        return False
    if not (is_exclusive(instr) or is_load_literal(instr) or is_single_register(instr)
            or is_store_pair(instr) or is_st1(instr)):
        return False
    if has_writeback(instr) and rn(instr) == reg:
        return False
    return not loads_general_register(instr, reg)


def is_branch(instr):
    return ((instr & 0xFE000000) == 0xD6000000 or (instr & 0xFE000000) == 0x54000000
            or (instr & 0x7C000000) == 0x14000000 or (instr & 0x7E000000) == 0x34000000
            or (instr & 0x7E000000) == 0x36000000)


def is_erratum_last(instr, reg):
    return is_unsigned_immediate(instr) and rn(instr) == reg


def find_unpatched_sites(code, base_address):
    """Return the addresses of ADRPs that start an unpatched erratum 843419 sequence."""
    words = len(code) // 4
    word = lambda index: struct.unpack_from("<I", code, index * 4)[0]
    sites = []
    first = ((0xFF8 - base_address) % 0x1000) // 4 - 0x400 if base_address % 4 == 0 else words
    for page_end in range(first, words, 0x400):
        for index in (page_end, page_end + 1):
            if index < 0 or index + 2 >= words or not is_adrp(word(index)):
                continue
            reg = rt(word(index))
            if not is_erratum_second(word(index + 1), reg):
                continue
            third = word(index + 2)
            if is_erratum_last(third, reg) or (
                    index + 3 < words and not is_branch(third) and is_erratum_last(word(index + 3), reg)):
                sites.append(base_address + index * 4)
    return sites


def executable_sections(elf):
    if elf[:4] != b"\x7fELF" or elf[4] != 2 or elf[5] != 1:
        raise ValueError("not a little-endian ELF64 file")
    machine = struct.unpack_from("<H", elf, 18)[0]
    if machine != EM_AARCH64:
        raise ValueError(f"not an AArch64 ELF (e_machine {machine})")
    shoff = struct.unpack_from("<Q", elf, 40)[0]
    shentsize, shnum = struct.unpack_from("<HH", elf, 58)
    for index in range(shnum):
        _, kind, flags, address, offset, size = struct.unpack_from("<IIQQQQ", elf, shoff + index * shentsize)
        if kind == SHT_PROGBITS and flags & SHF_EXECINSTR:
            yield address, elf[offset:offset + size]


def main(argv):
    if len(argv) != 2:
        print("usage: check_a53_erratum_843419.py <aarch64-elf>", file=sys.stderr)
        return 2
    with open(argv[1], "rb") as handle:
        elf = handle.read()
    try:
        sections = list(executable_sections(elf))
    except ValueError as error:
        print(f"{argv[1]}: {error}", file=sys.stderr)
        return 2
    sites = [site for address, code in sections for site in find_unpatched_sites(code, address)]
    for site in sites:
        print(f"{argv[1]}: unpatched Cortex-A53 erratum 843419 sequence at 0x{site:x}", file=sys.stderr)
    if sites:
        return 1
    scanned = sum(len(code) for _, code in sections)
    if scanned == 0:
        print(f"{argv[1]}: no executable bytes to scan", file=sys.stderr)
        return 2
    print(f"{argv[1]}: no unpatched Cortex-A53 erratum 843419 sequences in {scanned} executable bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
