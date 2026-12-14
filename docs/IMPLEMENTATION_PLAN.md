# Ordered implementation backlog

1. **Transaction integrity, offline.** Factor the estate purchase sequence into a service with a test wallet and durable entitlement store. Inject failure before and after each persistence and delivery step. Require idempotent retry, no second debit, and reconciliation after restart. Establish whether the game exposes a reliable recovery mechanism before enabling live testing.
2. **Capabilities and isolation.** Add a versioned runtime response with game build, mod version, profile identity and supported operations. Reject unknown or stale claims for activation. Establish a disposable single-player profile, verify its location and backup and record clean removal before any live test.
3. **Geometry.** Establish an authorized source for placements and local meshes. While blocked, build an original multilevel scene fixture with floor, wall, door and separate collision. Test picking, clipping, occlusion, scale, texture assignment and frame budgets. Compare a permitted real building when available.
4. **Access.** Separate door identity, lock, interaction, traversal and collision evidence. Require reversible entry and exit on a verified build. Keep new room construction separate from existing rooms.
5. **Commerce.** Verify native photo display, listing counts, ownership reload and removal on the isolated profile. Add signed provenance, conflict reporting and recovery for interrupted installs.
6. **Vehicles.** Require validated model and customization descriptors, dedicated preview, preset application and restoration before native tuning listings.
7. **Production.** Run the remaining regression and human workflows, record performance and dependency licenses, and obtain a publishing decision.
