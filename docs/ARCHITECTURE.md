# Offline property workflow

Run **Open Offline Studio.cmd** after building the release editor. It opens %LOCALAPPDATA%\VodkaEdit\Studio\Projects with separate settings and generated terrain. Folder selection can still switch to real files. Stay in Studio for development.

Use Template → Workshop yard. Edit the placement, price and sale intent. Choose a creator-owned picture if desired. Set the creator name in Property packages and export to a new .vodka file. Export uses current edits, even before Save. To import, open a different empty project folder and use Import. The saved document appears in Premises. Delete that document in an offline project to remove it. This leaves the PNG and any ownership data intact. Reimport can reuse identical artwork.

## Data path

1. Store and Doc retain format 1 loose files, undo and unknown fields. The package boundary accepts a narrower subset. package.rs validates model references against the built-in library, checks the price, rejects planned doors and unknown extensions, removes notes and converts an optional PNG or JPEG to a centred 512 px square PNG.
2. Version 1 is UTF-8 JSON. The manifest contains property ID, creator, package version, schema, runtime target, capability names, dependencies, conflicts and an empty verified game version list. SHA-256 covers the compact serde_json tuple of manifest, property and base64 cover, in serialization order. This detects incidental alterations. It provides no publisher authentication.
3. Import checks the envelope, reconstructs the expected manifest, validates canonical property fields and searches open documents, disk and catalog for conflicting IDs. Package filenames are derived locally. Temporary files are synced and persisted without overwriting. The cover is published first, the JSON last. A failed JSON publish removes only newly created artwork. Process interruption can leave orphan artwork.
4. VodkaShop already reads premises/*.json during startup. The C++ contract uses the production catalog loader directly. Only the editor reads .vodka containers. Runtime compatibility with a specific game build has yet to be verified.
5. The viewport applies inspection state to a transient Scene. The shader discards map fragments above the selected signed plane, then clears the plane before drawing props. Ground queries remain unchanged. Solo retains the original prop ID for picking. Inspection state is excluded from packages.
