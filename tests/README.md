# Tests

Library unit tests live next to the code (cargo test --offline --workspace, 43 tests). The end-to-end application self-test is built into the application:

    dist\SketchCraft3D.exe --selftest out.txt

See docs/TEST_EVIDENCE.md for recorded results and docs/selftest_release.txt for the raw output.
