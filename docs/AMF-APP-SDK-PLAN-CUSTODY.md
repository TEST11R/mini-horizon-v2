# Application SDK workflow proposal custody

AI work, NOT RELEASE, not independently reviewed by a human specialist.

The typed V2 application SDK now rejects a substituted proposal even when its public coordinates and step IDs are identical. It compares the complete existing canonical definition digest (including dependencies, action approval flags, attempts, timeouts and byte quotas) to the exact requested definition. The existing canonical planner and per-step Guard are unchanged. A second authenticated catalogue/app observation after planning rejects stale or crossed identity and catalogue state. Neither a plan nor a binding is an authorization.

ERA, 2026-12-28: on exact V2 parent 0b0654c1af2db528f29f07c96bacfa0bb1ce3e70, job_9ebe5219671d reproduced acceptance of an incorrect same-coordinate proposal with an altered timeout. After the fix, job_16f4d681f766 passed the focused regression (including changed application identity during planning), the full pinned Rust 1.85 check script, formatting, strict Clippy, 127 Rust test passes across the check, including generated-project tests, eight Python template tests, and optimized build. The same test retains zero Guard authorization calls during planning and continues to test invocation denial and result withholding.

No new router, transport, dependency, credential, authority or production activation was added.
