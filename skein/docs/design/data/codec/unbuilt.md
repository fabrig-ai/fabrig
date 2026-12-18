# Codecs from schemas: unbuilt

- A family whose codec crate stands apart from its owner keeps its schema text in the codec crate, beside its generated code and its drift test, and the owner re-exports the text: `smith-local-protocol`'s `local-store-v1.schema` still sits in the owner, `smith-local-protocol`, while `smith-local-protocol-codec` holds its generated code. (The codec README's status file, Not yet, after temper's own-files execution.)
- Question: whether a helper over `Record` should own a piece's whole loop, splitting, charging and decoding each item and reporting both a framing failure and the item's `Problem`, where today `piece::split_within` holds the split, the charge and the bound and each owner loops and decodes. (The codec README, Open questions.)
- Question: whether a plan should match a held type renamed in its own family through the held texts it is given and their former names, where today a holder's `holds` clause is compared as it is spelled and such a rename has no plan. (The codec README, Open questions.)
- Question: maps and sets in the schema language, as sorted lists whose keys are checked unique, when a record needs one. (The codec README, Open questions.)
- Question: variable-width integer encodings, if a payload shows that fixed widths cost too much. (The codec README, Open questions.)
- Question: the same generator writing JSON codecs over `skein-json` from schemas. (The codec README, Open questions.)
- Question: a generator for another language, for a peer not built on skein, if one appears. (The codec README, Open questions.)
- Question: running an owner's written converter at a store's read, where its owner reads the value itself, rather than only at open through a written job. (`layouts.md`, Open questions.)
- Question: whether domain types that copy a record field for field with no rule of their own, such as jig's component manifests in its records crate, should be the records themselves; each owner judges its own. (`maps.md`, Later and open questions.)
