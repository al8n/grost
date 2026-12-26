#!/usr/bin/env python3
"""Verify all 53 allocator and container plant patches in a single CI pass.

Runs baseline control tests first under `-Dwarnings`, then applies each patch
in isolation, verifies it is caught in its expected mode (`runtime`,
`runtime_or_abort`, `doctest`, or `compile_fail`), always reverts the working
tree, and writes a 53-row Markdown verdict table to stdout and
`$GITHUB_STEP_SUMMARY`.
"""

from __future__ import annotations

import os
import pathlib
import re
import subprocess
import sys
import time
from dataclasses import dataclass

ANSI_RE = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")
RUNNING_RE = re.compile(r"running (\d+) tests?")
FAILED_TEST_RE = re.compile(r"^test (.+?) \.\.\. FAILED$", re.MULTILINE)
PANIC_RE = re.compile(r"panicked at .*?:\n\s*(.+)")
ABORT_RE = re.compile(
    r"(memory allocation of \d+ bytes(?:\s*\(aligned to \d+ bytes\))? failed|SIGABRT|signal:\s*6|process abort)",
    re.IGNORECASE,
)

RUSTFLAGS = "-Dwarnings -C debuginfo=0 -C codegen-units=16"


@dataclass(frozen=True)
class Control:
    label: str
    cmd: tuple[str, ...]


@dataclass(frozen=True)
class Plant:
    group: str
    patch: str
    mode: str  # "runtime" | "runtime_or_abort" | "doctest" | "compile_fail"
    cargo_args: tuple[str, ...]
    test_name: str = ""
    expected_errors: tuple[str, ...] = ()

    @property
    def rel_path(self) -> str:
        return f"{self.group}/{self.patch}"


CONTROLS: tuple[Control, ...] = (
    Control(
        "grost-proto --all-features --lib",
        ("cargo", "test", "-p", "grost-proto", "--all-features", "--lib", "--", "--test-threads=1"),
    ),
    Control(
        "grost-proto --all-features --test allocators",
        (
            "cargo",
            "test",
            "-p",
            "grost-proto",
            "--all-features",
            "--test",
            "allocators",
            "--",
            "--test-threads=1",
        ),
    ),
    Control(
        "grost-proto --all-features --test allocations",
        (
            "cargo",
            "test",
            "-p",
            "grost-proto",
            "--all-features",
            "--test",
            "allocations",
            "--",
            "--test-threads=1",
        ),
    ),
    Control(
        "grost-proto --all-features --doc refusals",
        ("cargo", "test", "-p", "grost-proto", "--all-features", "--doc", "refusals"),
    ),
    Control(
        "grost-grammar --test refusals",
        ("cargo", "test", "-p", "grost-grammar", "--test", "refusals"),
    ),
    Control(
        "grost-family --lib",
        ("cargo", "test", "-p", "grost-family", "--lib", "--", "--test-threads=1"),
    ),
    Control(
        "grost-family --doc refusals",
        ("cargo", "test", "-p", "grost-family", "--doc", "refusals"),
    ),
)


PLANTS: tuple[Plant, ...] = (
    # Group 1: allocators-1-2 (7 patches)
    Plant(
        "allocators-1-2",
        "a_list_that_ends-1.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--test", "allocators"),
        "a_list_that_ends",
    ),
    Plant(
        "allocators-1-2",
        "a_list_that_ends-2.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--test", "allocators"),
        "a_list_that_ends",
    ),
    Plant(
        "allocators-1-2",
        "a_selector_in_the_call-1.patch",
        "compile_fail",
        ("-p", "grost-proto", "--all-features", "--test", "allocators"),
        expected_errors=("E0277", "E0308"),
    ),
    Plant(
        "allocators-1-2",
        "every_refusal-1.patch",
        "runtime_or_abort",
        ("-p", "grost-proto", "--all-features", "--test", "allocators"),
        "every_refusal",
    ),
    Plant(
        "allocators-1-2",
        "every_refusal-2.patch",
        "runtime_or_abort",
        ("-p", "grost-proto", "--all-features", "--test", "allocators"),
        "every_refusal",
    ),
    Plant(
        "allocators-1-2",
        "nobody_asks_global-1.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--test", "allocators"),
        "nobody_asks_global",
    ),
    Plant(
        "allocators-1-2",
        "nobody_asks_global-2.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--test", "allocators"),
        "nobody_asks_global",
    ),
    # Group 2: allocators-3-5 (9 patches)
    Plant(
        "allocators-3-5",
        "bytes_in_arena-1.patch",
        "doctest",
        ("-p", "grost-proto", "--all-features"),
        "refusals::ABytesInAnArena",
    ),
    Plant(
        "allocators-3-5",
        "cower_in_arena-1.patch",
        "doctest",
        ("-p", "grost-proto", "--all-features"),
        "refusals::ACowerTextInAnArena",
    ),
    Plant(
        "allocators-3-5",
        "grammar_allocator_span-1.patch",
        "runtime",
        ("-p", "grost-grammar", "--test", "refusals"),
        "allocator_and_needs_refusals",
    ),
    Plant(
        "allocators-3-5",
        "grammar_allocator_twice-1.patch",
        "runtime",
        ("-p", "grost-grammar", "--test", "refusals"),
        "allocator_and_needs_refusals",
    ),
    Plant(
        "allocators-3-5",
        "grammar_needs_without_allocator-1.patch",
        "runtime",
        ("-p", "grost-grammar", "--test", "refusals"),
        "allocator_and_needs_refusals",
    ),
    Plant(
        "allocators-3-5",
        "grammar_unused_allocator-1.patch",
        "runtime",
        ("-p", "grost-grammar", "--test", "refusals"),
        "allocator_and_needs_refusals",
    ),
    Plant(
        "allocators-3-5",
        "packvec_header_room-1.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--test", "allocators"),
        "packvec_list_in_allocators",
    ),
    Plant(
        "allocators-3-5",
        "packvec_list_of_messages-1.patch",
        "doctest",
        ("-p", "grost-proto", "--all-features"),
        "refusals::APackedListOfMessages",
    ),
    Plant(
        "allocators-3-5",
        "packvec_try_from_shared_vec-1.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--test", "allocators"),
        "packvec_list_in_allocators",
    ),
    # Group 3: allocators-4 (7 patches)
    Plant(
        "allocators-4",
        "default_in_direct_bound-1.patch",
        "compile_fail",
        ("-p", "grost-family", "--lib"),
        expected_errors=("E0277",),
    ),
    Plant(
        "allocators-4",
        "packvec_header_room_underestimate-1.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--test", "allocators"),
        "packvec_header_room_one_request_per_alignment",
    ),
    Plant(
        "allocators-4",
        "price_selector_behind_box-1.patch",
        "compile_fail",
        ("-p", "grost-family", "--lib"),
        expected_errors=("E0277",),
    ),
    Plant(
        "allocators-4",
        "rule2_decode_for_every_a-1.patch",
        "compile_fail",
        ("-p", "grost-family", "--lib"),
        expected_errors=("E0283", "E0282"),
    ),
    Plant(
        "allocators-4",
        "rule2_default_for_every_a-1.patch",
        "compile_fail",
        ("-p", "grost-family", "--lib"),
        expected_errors=("E0283", "E0282"),
    ),
    Plant(
        "allocators-4",
        "trade_debug_asks_alloc_debug-1.patch",
        "compile_fail",
        ("-p", "grost-family", "--lib"),
        expected_errors=("E0277",),
    ),
    Plant(
        "allocators-4",
        "url_in_arena-1.patch",
        "doctest",
        ("-p", "grost-family",),
        "refusals::ABookmarkInAnArena",
    ),
    # Group 4: containers-1 (10 patches)
    Plant(
        "containers-1",
        "01-hash-table-undercharge.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--test", "allocations"),
        "a_hash_table_pays_for_its_buckets",
    ),
    Plant(
        "containers-1",
        "02-indexmap-undercharge.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--test", "allocations"),
        "an_index_map_pays_for_its_storage",
    ),
    Plant(
        "containers-1",
        "03-array-overflow-wrong-kind.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "shape::array::tests::core_only_array_round_trip_and_refusals",
    ),
    Plant(
        "containers-1",
        "04-arrayvec-overflow-wrong-kind.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "shape::arrayvec::tests::core_only_arrayvec_round_trip_and_overflow",
    ),
    Plant(
        "containers-1",
        "05-smallvec-charges-inline.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--test", "allocations"),
        "slices_and_inline_containers_pay_for_what_they_take",
    ),
    Plant(
        "containers-1",
        "06-f16-varint-allows-overflow.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "groto::leaf::tests::half_floats",
    ),
    Plant(
        "containers-1",
        "07-f16-packed-big-endian.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "groto::leaf::tests::half_floats",
    ),
    Plant(
        "containers-1",
        "08-uuid-reverses-bytes.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "groto::leaf::tests::uuids",
    ),
    Plant(
        "containers-1",
        "09-counted-slice-undercharge.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--test", "allocations"),
        "slices_and_inline_containers_pay_for_what_they_take",
    ),
    Plant(
        "containers-1",
        "10-triomphe-counter-overcharge.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "shape::tests::triomphe_arcs",
    ),
    # Group 5: containers-4 (7 patches)
    Plant(
        "containers-4",
        "01-presence-null-skipped-as-unknown.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "groto::field::tests::with_null_adds_clear_form",
    ),
    Plant(
        "containers-4",
        "02-presence-null-ignores-refuse.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "groto::field::tests::presence_scalar_core_only",
    ),
    Plant(
        "containers-4",
        "03-presence-null-bad-length-accepted.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "groto::field::tests::presence_scalar_core_only",
    ),
    Plant(
        "containers-4",
        "04-presence-keep-keeps-null-when-unselected.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "narrow::tests::presence_keep_and_complete",
    ),
    Plant(
        "containers-4",
        "05-presence-container-allows-record-after-null-under-refuse.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "groto::field::tests::presence_streamed_list_and_map",
    ),
    Plant(
        "containers-4",
        "06-presence-encode-omits-null-record.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "groto::field::tests::presence_scalar_core_only",
    ),
    Plant(
        "containers-4",
        "07-presence-plain-option-takes-null-record.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "groto::field::tests::what_a_record_is",
    ),
    # Group 6: containers-5 (6 patches)
    Plant(
        "containers-5",
        "01-defaults-nonnull-null-record-skipped.patch",
        "runtime",
        ("-p", "grost-family", "--lib"),
        "tests::defaults::defaults_refusals_and_policies",
    ),
    Plant(
        "containers-5",
        "02-defaults-nullable-null-becomes-default.patch",
        "runtime",
        ("-p", "grost-family", "--lib"),
        "tests::defaults::defaults_hand_derived_vectors_and_four_shapes",
    ),
    Plant(
        "containers-5",
        "03-defaults-encode-omits-default-value.patch",
        "runtime",
        ("-p", "grost-family", "--lib"),
        "tests::defaults::defaults_hand_derived_vectors_and_four_shapes",
    ),
    Plant(
        "containers-5",
        "04-defaults-encode-omits-null-record.patch",
        "runtime",
        ("-p", "grost-family", "--lib"),
        "tests::defaults::defaults_hand_derived_vectors_and_four_shapes",
    ),
    Plant(
        "containers-5",
        "05-defaults-borrowed-shape-fills-default.patch",
        "runtime",
        ("-p", "grost-family", "--lib"),
        "tests::defaults::defaults_hand_derived_vectors_and_four_shapes",
    ),
    Plant(
        "containers-5",
        "06-defaults-complete-drops-default.patch",
        "runtime",
        ("-p", "grost-family", "--lib"),
        "tests::defaults::defaults_hand_derived_vectors_and_four_shapes",
    ),
    # Group 7: containers-3 (7 patches)
    Plant(
        "containers-3",
        "01-via-decode-wrong-error-offset.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "proxy::tests::core_only_proxy_via_and_leaf_vectors",
    ),
    Plant(
        "containers-3",
        "02-leaf-always-every-pattern.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "proxy::tests::heap_tests::leaf_newtype_four_shapes_and_options",
    ),
    Plant(
        "containers-3",
        "03-leaf-ignores-repr-every-pattern.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "proxy::tests::core_only_proxy_via_and_leaf_vectors",
    ),
    Plant(
        "containers-3",
        "04-nullable-of-always-present.patch",
        "runtime",
        ("-p", "grost-proto", "--all-features", "--lib"),
        "proxy::tests::heap_tests::nested_foreign_writers_and_sinks",
    ),
    Plant(
        "containers-3",
        "05-with-wire-allows-fixed32-on-u64.patch",
        "doctest",
        ("-p", "grost-proto", "--all-features"),
        "refusals::AnUnsupportedWireOption",
    ),
    Plant(
        "containers-3",
        "06-with-packed-allows-u8-varint.patch",
        "doctest",
        ("-p", "grost-proto", "--all-features"),
        "refusals::AnUnsupportedPackedOption",
    ),
    Plant(
        "containers-3",
        "07-repacked-allows-map.patch",
        "doctest",
        ("-p", "grost-proto", "--all-features"),
        "refusals::AMapRepackedAtFieldLevel",
    ),
)


@dataclass
class ResultRow:
    index: int
    plant: Plant
    applies: bool
    caught: bool
    detail: str
    elapsed: float


def strip_ansi(text: str) -> str:
    return ANSI_RE.sub("", text)


def run_cmd(
    cmd: tuple[str, ...] | list[str], cwd: pathlib.Path, env: dict[str, str]
) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        list(cmd),
        cwd=cwd,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        check=False,
    )


def git_status_clean(root: pathlib.Path, env: dict[str, str]) -> str:
    proc = run_cmd(["git", "status", "--porcelain"], root, env)
    if proc.returncode != 0:
        raise RuntimeError(f"git status failed: {proc.stdout}")
    return proc.stdout.strip()


def bump_mtimes(paths: list[pathlib.Path], last_seen: dict[pathlib.Path, int]) -> None:
    """Ensure every touched source file's mtime strictly advances without jumping to the future."""
    for path in paths:
        if not path.exists():
            continue
        prev = last_seen.get(path, 0)
        cur = path.stat().st_mtime_ns
        while cur <= prev:
            time.sleep(0.02)
            os.utime(path, None)
            cur = path.stat().st_mtime_ns
        last_seen[path] = cur


def sanitize_cell(text: str, limit: int = 140) -> str:
    compact = " ".join(text.replace("|", "\\|").replace("`", "'").split())
    if len(compact) > limit:
        return compact[: limit - 3] + "..."
    return compact


def extract_first_error_line(output: str, expected_errors: tuple[str, ...]) -> tuple[str | None, str]:
    for code in expected_errors:
        marker = f"error[{code}]"
        for line in output.splitlines():
            if marker in line:
                return code, line.strip()
    return None, ""


def extract_failure_detail(output: str, fallback_test: str) -> str:
    failed_tests = FAILED_TEST_RE.findall(output)
    panic = PANIC_RE.search(output)
    abort = ABORT_RE.search(output)
    test_label = ", ".join(failed_tests[:2]) if failed_tests else fallback_test
    if panic:
        return f"`{test_label}`: {panic.group(1).strip()}"
    if abort:
        return f"`{test_label}`: {abort.group(1).strip()}"
    if (
        "Test compiled successfully, but it's marked `compile_fail`" in output
        or "test did not fail to compile" in output
    ):
        return f"`{test_label}`: compile_fail example unexpectedly compiled"
    return f"`{test_label}` failed"


def total_tests_run(output: str) -> int:
    return sum(int(m.group(1)) for m in RUNNING_RE.finditer(output))


def verify_plant(
    index: int,
    plant: Plant,
    root: pathlib.Path,
    patches_dir: pathlib.Path,
    env: dict[str, str],
    last_seen: dict[pathlib.Path, int],
) -> ResultRow:
    t0 = time.monotonic()
    patch_file = patches_dir / plant.rel_path

    check = run_cmd(["git", "apply", "--check", str(patch_file)], root, env)
    if check.returncode != 0:
        return ResultRow(
            index,
            plant,
            applies=False,
            caught=False,
            detail=f"git apply --check failed: {strip_ansi(check.stdout).strip()}",
            elapsed=time.monotonic() - t0,
        )

    apply_proc = run_cmd(["git", "apply", str(patch_file)], root, env)
    if apply_proc.returncode != 0:
        return ResultRow(
            index,
            plant,
            applies=False,
            caught=False,
            detail=f"git apply failed: {strip_ansi(apply_proc.stdout).strip()}",
            elapsed=time.monotonic() - t0,
        )

    touched: list[pathlib.Path] = []
    try:
        diff_names = run_cmd(["git", "diff", "--name-only"], root, env)
        touched = [root / line.strip() for line in diff_names.stdout.splitlines() if line.strip()]
        bump_mtimes(touched, last_seen)

        if plant.mode in ("runtime", "runtime_or_abort"):
            build_cmd = ("cargo", "test", *plant.cargo_args, "--no-run")
            build = run_cmd(build_cmd, root, env)
            build_out = strip_ansi(build.stdout)
            if build.returncode != 0:
                first_err = next(
                    (ln.strip() for ln in build_out.splitlines() if ln.lstrip().startswith("error")),
                    build_out.strip().splitlines()[-1] if build_out.strip() else "build failed",
                )
                return ResultRow(
                    index,
                    plant,
                    applies=True,
                    caught=False,
                    detail=f"unexpected compile error under -Dwarnings: {first_err}",
                    elapsed=time.monotonic() - t0,
                )

            test_cmd = (
                "cargo",
                "test",
                *plant.cargo_args,
                plant.test_name,
                "--",
                "--exact",
                "--test-threads=1",
                "--nocapture",
            )
            run = run_cmd(test_cmd, root, env)
            out = strip_ansi(run.stdout)
            ran = total_tests_run(out)
            failed_summary = "test result: FAILED." in out
            passed_summary = "test result: ok." in out
            aborted = plant.mode == "runtime_or_abort" and bool(ABORT_RE.search(out))

            if run.returncode != 0 and ran == 1 and not passed_summary and (failed_summary or aborted):
                return ResultRow(
                    index,
                    plant,
                    applies=True,
                    caught=True,
                    detail=extract_failure_detail(out, plant.test_name),
                    elapsed=time.monotonic() - t0,
                )
            return ResultRow(
                index,
                plant,
                applies=True,
                caught=False,
                detail=f"not caught (rc={run.returncode}, ran={ran}, failed={failed_summary}, aborted={aborted})",
                elapsed=time.monotonic() - t0,
            )

        if plant.mode == "doctest":
            doc_cmd = ("cargo", "test", *plant.cargo_args, "--doc", plant.test_name)
            run = run_cmd(doc_cmd, root, env)
            out = strip_ansi(run.stdout)
            ran = total_tests_run(out)
            failed_summary = "test result: FAILED." in out
            if run.returncode != 0 and ran >= 1 and failed_summary:
                return ResultRow(
                    index,
                    plant,
                    applies=True,
                    caught=True,
                    detail=extract_failure_detail(out, plant.test_name),
                    elapsed=time.monotonic() - t0,
                )
            return ResultRow(
                index,
                plant,
                applies=True,
                caught=False,
                detail=f"doctest not caught (rc={run.returncode}, ran={ran}, failed={failed_summary})",
                elapsed=time.monotonic() - t0,
            )

        if plant.mode == "compile_fail":
            build_cmd = ("cargo", "test", *plant.cargo_args, "--no-run")
            run = run_cmd(build_cmd, root, env)
            out = strip_ansi(run.stdout)
            code, err_line = extract_first_error_line(out, plant.expected_errors)
            if run.returncode != 0 and code is not None:
                return ResultRow(
                    index,
                    plant,
                    applies=True,
                    caught=True,
                    detail=err_line,
                    elapsed=time.monotonic() - t0,
                )
            return ResultRow(
                index,
                plant,
                applies=True,
                caught=False,
                detail=(
                    f"expected {plant.expected_errors} compile error, got rc={run.returncode}"
                ),
                elapsed=time.monotonic() - t0,
            )

        raise ValueError(f"unknown mode: {plant.mode}")
    finally:
        revert = run_cmd(["git", "checkout", "--", "."], root, env)
        if revert.returncode != 0:
            raise RuntimeError(f"git checkout -- . failed: {revert.stdout}")
        bump_mtimes(touched, last_seen)
        dirty = git_status_clean(root, env)
        if dirty:
            raise RuntimeError(f"working tree dirty after revert:\n{dirty}")


def append_summary(markdown: str) -> None:
    summary_path = os.environ.get("GITHUB_STEP_SUMMARY")
    if not summary_path:
        return
    with open(summary_path, "a", encoding="utf-8") as fh:
        fh.write(markdown)
        if not markdown.endswith("\n"):
            fh.write("\n")


def main() -> int:
    start_all = time.monotonic()
    env = dict(os.environ)
    env["CARGO_TERM_COLOR"] = "never"
    env["RUST_BACKTRACE"] = "1"
    env["RUSTFLAGS"] = RUSTFLAGS

    root_proc = subprocess.run(
        ["git", "rev-parse", "--show-toplevel"],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        check=True,
    )
    root = pathlib.Path(root_proc.stdout.strip())
    patches_dir = root / "ci" / "verify_plants" / "patches"

    dirty = git_status_clean(root, env)
    if dirty:
        print(f"ERROR: working tree is not clean before verification:\n{dirty}", file=sys.stderr)
        return 2

    disk_patches = sorted(
        p.relative_to(patches_dir).as_posix() for p in patches_dir.rglob("*.patch")
    )
    table_patches = sorted(p.rel_path for p in PLANTS)
    if len(PLANTS) != 53 or disk_patches != table_patches:
        print(
            f"ERROR: patch inventory mismatch (table={len(PLANTS)}, disk={len(disk_patches)})",
            file=sys.stderr,
        )
        only_disk = sorted(set(disk_patches) - set(table_patches))
        only_table = sorted(set(table_patches) - set(disk_patches))
        if only_disk:
            print(f"  only on disk: {only_disk}", file=sys.stderr)
        if only_table:
            print(f"  only in table: {only_table}", file=sys.stderr)
        return 2

    print("=== Step 1: Baseline controls (unpatched tree, -Dwarnings) ===")
    control_lines: list[str] = [
        "## Verify All 53 Plant Patches",
        "",
        "### Baseline Controls (`-Dwarnings`)",
        "",
        "| Control | Result | Tests Run | Time |",
        "|---|---|---|---|",
    ]
    controls_ok = True
    for ctrl in CONTROLS:
        t0 = time.monotonic()
        proc = run_cmd(ctrl.cmd, root, env)
        elapsed = time.monotonic() - t0
        out = strip_ansi(proc.stdout)
        ran = total_tests_run(out)
        ok = (
            proc.returncode == 0
            and ran > 0
            and "test result: ok." in out
            and "test result: FAILED." not in out
        )
        status = "PASS" if ok else f"FAIL (rc={proc.returncode})"
        print(f"  [control] {ctrl.label}: {status} ({ran} tests, {elapsed:.1f}s)")
        control_lines.append(f"| `{ctrl.label}` | {status} | {ran} | {elapsed:.1f}s |")
        if not ok:
            controls_ok = False
            print(out)

    if not controls_ok:
        md = "\n".join(control_lines) + "\n\n**Aborted: baseline controls failed.**\n"
        print("\n" + md)
        append_summary(md)
        return 1

    print("\n=== Step 2: Verifying all 53 plant patches ===")
    last_seen: dict[pathlib.Path, int] = {}
    rows: list[ResultRow] = []
    for idx, plant in enumerate(PLANTS, 1):
        row = verify_plant(idx, plant, root, patches_dir, env, last_seen)
        rows.append(row)
        tag = "CAUGHT" if (row.applies and row.caught) else "FAILED"
        print(f"  [{idx:02d}/53] {plant.rel_path} ({plant.mode}) -> {tag} ({row.elapsed:.1f}s): {row.detail}")

    caught_count = sum(1 for r in rows if r.applies and r.caught)
    total_elapsed = time.monotonic() - start_all

    md_lines = [
        *control_lines,
        "",
        f"### Plant Patch Matrix ({caught_count}/53 caught in {total_elapsed:.1f}s)",
        "",
        "| # | Group | Patch | Applies | Mode | Caught? | Catching Test / Error |",
        "|---:|---|---|---|---|---|---|",
    ]
    for r in rows:
        applies_s = "yes" if r.applies else "NO"
        caught_s = "YES" if (r.applies and r.caught) else "NO"
        md_lines.append(
            f"| {r.index} | `{r.plant.group}` | `{r.plant.patch}` | {applies_s} | `{r.plant.mode}` | {caught_s} | {sanitize_cell(r.detail)} |"
        )
    md_lines.append("")
    md_lines.append(
        f"**Summary:** {len(CONTROLS)}/{len(CONTROLS)} baseline controls passed; "
        f"**{caught_count}/53** plant patches applied cleanly and were caught."
    )
    md = "\n".join(md_lines) + "\n"
    print("\n" + md)
    append_summary(md)

    return 0 if caught_count == len(PLANTS) else 1


if __name__ == "__main__":
    raise SystemExit(main())
