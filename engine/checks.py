"""Separate the CPU checks in mixed suites and probe drawing without Intel's cleaner."""

import argparse
import subprocess


# Outside these groups a test runs by default. Review a changed group before
# excluding any new test. Counts include ignored tests in libtest's inventory.
METAL = {
    "by_hand::ours_gives_as_much_light_as_there_is": 1,
    "a_picture_that_is_not_right_ends_with_one": 1,
    "live::play::tests::a_film_has_all_of_the_way": 1,
    "live::play::tests::the_picture_can_get_brighter_without_moving": 1,
    "live::tests::": 10,
    "ours::tests::": 4,
    "moving::tests::": 45,
    "still::tests::": 16,
    "still::watch::tests::": 2,
    "fill::drawn::": 1,
    "follow::tests::drawn::": 10,
    "host::tests::": 1,
    "light_is_as_bright_as_in_the_pictures_of_others": 1,
    "clean::tests::": 22,
    "gpu::buffer::": 1,
    "gpu::letter::": 2,
    "gpu::pool::": 1,
    "gpu::stopwatch::": 2,
    "gpu::uploads::": 3,
    "openpbr::tests::": 3,
    "picture::receipts::": 1,
    "renderer::": 273,
    "scene::light::tests::": 18,
    "scene::tests::": 7,
    "trace::software::tests::": 6,
    "trace::tests::": 21,
    "tests::the_poster_keeps_its_colors": 1,
    "handover::tests::": 1,
    "app::tests::": 56,
    "canvas::tests::": 6,
    "film::tests::": 16,
    "interface::tests::": 4,
    "world::tests::": 4,
}

# These never ask for a device. The film interruption test does when ffmpeg is installed.
WITHOUT_METAL = {
    "ours::tests::what_is_missing_for_the_same_reason_shares_a_note",
    "still::tests::both_sides_name_the_same_library",
    "clean::tests::a_noise_remover_may_fail_now_and_then",
    "clean::tests::pictures_with_many_samples_are_worth_more_care",
    "renderer::tests::skin::thick_blocks_are_right",
    "renderer::tests::skin::walks_through_plates_are_right",
    "scene::light::tests::a_beam_needs_sound_numbers",
    "scene::light::tests::the_known_answers_are_right",
    "scene::light::tests::what_has_no_size_is_refused",
    "trace::software::tests::limits_are_the_same_on_the_card",
    "trace::software::tests::new_trees_get_rare",
    "trace::software::tests::there_is_room_for_as_many_objects_as_there_can_be",
    "film::tests::a_film_that_cannot_get_its_name_stays",
    "film::tests::a_film_that_did_not_get_finished_stays_when_somebody_makes_it_again",
    "film::tests::a_folder_can_have_a_dot_in_its_name",
    "film::tests::a_folder_that_looks_empty_is_empty",
    "film::tests::a_video_is_there_when_it_is_whole",
    "film::tests::what_cannot_be_written_is_known_before_the_first_picture",
    "interface::tests::rectangles_end_where_the_target_ends",
    "world::tests::a_reason_is_told_once_with_all_its_places",
}


def drawing_tests(names):
    drawing = set()
    for pattern, expected in METAL.items():
        matches = [name for name in names if name.startswith(pattern) and
                   (pattern.endswith("::") or name == pattern)]
        if len(matches) != expected:
            raise ValueError(f"review {pattern} in checks.py: expected {expected} tests, found {len(matches)}")
        drawing.update(matches)
    if WITHOUT_METAL - drawing:
        raise ValueError(f"unmatched CPU tests: {WITHOUT_METAL - drawing}")
    return drawing - WITHOUT_METAL


def test_names(command, *filters):
    listing = subprocess.check_output([*command, "--list", *filters], text=True)
    return [line[:-6] for line in listing.splitlines() if line.endswith(": test")]


def cpu():
    command = ["cargo", "test", "--locked", "--workspace", "--"]
    names = test_names(command)
    drawing = drawing_tests(names)
    if not drawing or not set(names) - drawing:
        raise ValueError("empty test selection")
    # --exact also applies to --skip. A module with the same name elsewhere
    # (e.g. sheet::live::tests) must keep its own checks.
    skip = [part for name in sorted(drawing) for part in ("--skip", name)]
    print(f"{len(names)} tests in the workspace, {len(drawing)} require Metal.", flush=True)
    subprocess.run([*command, "--test-threads=1", "--exact", *skip], check=True)


def probe(target, filters, count):
    # The tests normally share one device. After a compiler error on a virtual
    # Mac even a simple shader on that device can fail. Give each its own process.
    command = ["cargo", "test", "--locked", "-p", *target, "--"]
    tests = set(test_names(command, *filters)) - set(test_names(command, "--ignored", *filters))
    if len(tests) != count:
        raise ValueError(f"review {filters} in checks.py: expected {count} tests, found {len(tests)}")
    failed = []
    for name in sorted(tests):
        if subprocess.run([*command, "--exact", name]).returncode:
            failed.append(name)
    return failed


def metal():
    groups = [
        (["n3-render", "--example", "host"], ["tests::the_poster_keeps_its_colors"], 1),
        (["n3-render", "--lib"], ["renderer::tests::artwork::", "renderer::tests::camera::"], 8),
        (["n3-hydra", "--lib"], ["follow::tests::drawn::", "fill::drawn::"], 10),
        (["n3-viewer"], [
            "app::tests::the_bundled_scenes_can_be_opened_without_a_dialog",
            "app::tests::inspection::",
        ], 9),
    ]
    failed = []
    for target, filters, count in groups:
        failed.extend(probe(target, filters, count))
    if failed:
        raise SystemExit("Failed drawing tests:\n" + "\n".join(failed))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--metal", action="store_true", help="probe drawing instead of running CPU tests")
    if parser.parse_args().metal:
        metal()
    else:
        cpu()
