import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from check_a53_erratum_843419 import find_unpatched_sites

ADRP_X8 = 0xB0000108
STP_X10_X9_X29 = 0xA93CA7AA
LDR_X8_FROM_X8 = 0xF9402108
LDR_X8_FROM_SP = 0xF94003E8
ADD_X8_X8 = 0x91000108
MOV_X9_X0 = 0xAA0003E9
STR_X9_TO_X8_POST_INDEX = 0xF8008509
CBZ_X0 = 0xB4000040
B_TO_PATCH = 0x14000003
RET = 0xD65F03C0
BASE = 0x200000


def code_at_page_end(page_end_offset, *instructions):
    padding = page_end_offset // 4
    return struct.pack(f"<{padding + len(instructions)}I", *([RET] * padding), *instructions)


class FindUnpatchedSitesTest(unittest.TestCase):
    def test_vulnerable_sequence_is_reported(self):
        code = code_at_page_end(0xFF8, ADRP_X8, STP_X10_X9_X29, LDR_X8_FROM_X8, RET)
        self.assertEqual(find_unpatched_sites(code, BASE), [BASE + 0xFF8])

    def test_vulnerable_sequence_with_optional_third_instruction_is_reported(self):
        code = code_at_page_end(0xFFC, ADRP_X8, STP_X10_X9_X29, MOV_X9_X0, LDR_X8_FROM_X8)
        self.assertEqual(find_unpatched_sites(code, BASE), [BASE + 0xFFC])

    def test_patched_sequence_is_clean(self):
        code = code_at_page_end(0xFF8, ADRP_X8, STP_X10_X9_X29, B_TO_PATCH, RET)
        self.assertEqual(find_unpatched_sites(code, BASE), [])

    def test_non_matching_sequences_are_clean(self):
        self.assertEqual(find_unpatched_sites(code_at_page_end(0xFF8, ADRP_X8, ADD_X8_X8, LDR_X8_FROM_X8, RET), BASE), [])
        self.assertEqual(find_unpatched_sites(code_at_page_end(0xFF8, ADRP_X8, LDR_X8_FROM_SP, LDR_X8_FROM_X8, RET), BASE), [])
        self.assertEqual(find_unpatched_sites(code_at_page_end(0xFF4, ADRP_X8, STP_X10_X9_X29, LDR_X8_FROM_X8, RET), BASE), [])


    def test_second_instruction_writing_back_to_adrp_register_is_clean(self):
        code = code_at_page_end(0xFF8, ADRP_X8, STR_X9_TO_X8_POST_INDEX, LDR_X8_FROM_X8, RET)
        self.assertEqual(find_unpatched_sites(code, BASE), [])

    def test_second_instruction_loading_adrp_register_is_clean(self):
        code = code_at_page_end(0xFF8, ADRP_X8, LDR_X8_FROM_SP, LDR_X8_FROM_X8, RET)
        self.assertEqual(find_unpatched_sites(code, BASE), [])

    def test_branch_before_final_load_is_clean(self):
        code = code_at_page_end(0xFF8, ADRP_X8, STP_X10_X9_X29, CBZ_X0, LDR_X8_FROM_X8)
        self.assertEqual(find_unpatched_sites(code, BASE), [])


if __name__ == "__main__":
    unittest.main()
