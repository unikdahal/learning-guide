"""Article: "Operator fusion and specialization" (the code-size part of its worked example).
Sums the machine code of every instance of fusion.rs's generic `spec::kernel`, from the binary's symbol table,
and compares it with the one per-value-dispatch function that handles every operator.
Usage: python3 fusion_code_size.py target/release/examples/fusion
"""
import re, subprocess, sys

out = subprocess.run(["nm", "-S", "-C", sys.argv[1]], capture_output=True, text=True, check=True).stdout
sizes = {}
for line in out.splitlines():
    m = re.match(r"([0-9a-f]+) ([0-9a-f]+) [tT] (.*)$", line)
    if m:
        sizes.setdefault(m.group(3), int(m.group(2), 16))
kernels = {k: v for k, v in sizes.items() if re.search(r"fusion::spec::kernel::<", k)}
by_type = {}
for name, size in kernels.items():
    t = re.search(r"kernel::<(\w+),", name).group(1)
    by_type.setdefault(t, []).append(size)
dispatch = [v for k, v in sizes.items() if k.endswith("fusion::per_value_dispatch")]
print(f"spec::kernel instances: {len(kernels)}, {sum(kernels.values())} bytes of machine code in all")
for t in sorted(by_type):
    print(f"  {t}: {len(by_type[t])} instances, {sum(by_type[t])} bytes")
print(f"smallest instance {min(kernels.values())} bytes, largest {max(kernels.values())} bytes")
print(f"per_value_dispatch (one function, every operator): {dispatch[0] if dispatch else 'not found'} bytes")
