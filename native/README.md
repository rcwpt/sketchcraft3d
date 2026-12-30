# Native bridges

Reserved for the two small optional C/C++ interoperability layers described in docs/ARCHITECTURE.md:

- sketchup_sdk_bridge — official SketchUp C SDK, linked only with the skp-sdk feature.
- opencascade_bridge — minimal C++ B-Rep bridge, linked only with the occt feature.

No native sources are built in this repository yet; the default application is pure Rust plus Windows system DLLs.
