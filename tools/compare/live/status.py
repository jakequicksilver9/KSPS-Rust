"""Print the beach and a few stops of the rider (no keys, no writes but the idle timer)."""
import sys
import common

lv = common.Live()
try:
    print("beach", lv.beach)
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 5
    for i in range(n):
        print(common.desc(lv.s))
        lv.step([])
finally:
    lv.close()
