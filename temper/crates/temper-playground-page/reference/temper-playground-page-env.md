# temper-playground-page: build environment

## Internal

### `TEMPER_INTERNAL_PLAYGROUND_BASE_PATH`

- **Set:** internal
- **Reads:** At compile time, when building the WebAssembly page.
- **Form:** An absolute URL path without a trailing slash.
- **Absent:** An unset or empty value leaves the page at the root.
- Browser links stay under this mount.
- **Notes:** `temper/scripts/bundle.sh` passes the mount from `--hosted-playground MOUNT` and passes an empty value for `--playground`.
