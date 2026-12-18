# Community plugin catalog

## Submit a plugin

1. Publish your source and reproducible build instructions in a public GitHub repository. Include a license allowing redistribution. Put `manifest.json`, `README.md` and a self-contained `plugin.wasm` together at the repository root or in a subdirectory. A moderator can also rebuild the module. See the [example package](../examples/plugins/note-statistics) and [SDK guide](../docs/PLUGINS.md).
2. Use a unique plugin ID, a short manifest summary and the minimum capabilities needed. Describe usage and permissions in the README. PhiStudio shows a Markdown snapshot (UTF-8, up to 64 KiB). Use absolute HTTPS links. Images and embedded HTML are unsupported. The module limit is 16 MiB. Native plugins and separate resource files are unsupported here.
3. [Submit a GitHub issue](https://github.com/BigCamper68/PhiStudio-Rust/issues/new?title=%5BCatalog%5D%20&body=Repository%3A%20%0ACommit%20SHA%3A%20%0APackage%20directory%3A%20%0ABuild%20instructions%3A%20%0APermissions%3A%20). Include the repository, full 40-character commit SHA, package directory, build steps and justification for each permission. For updates, keep the same ID and repository, increase the plugin version and submit the new SHA. README changes also need review.

## Review and publish

Check ownership and license, inspect source, dependencies, README links and requested capabilities. Verify the submitted binary against a reproducible build or supply a reviewed rebuild. Use an isolated build environment without credentials for third-party code. Test behavior and resource use in a disposable library.

From the PhiStudio repository root on a branch based on `pL2`, stage the reviewed revision with Python 3 and Rust installed.

```sh
python3 tools/community-catalog.py stage OWNER/REPOSITORY FULL_COMMIT_SHA --category Analysis
python3 tools/community-catalog.py check
```

Categories are Analysis, Generation, Maintenance and Other. Use `--directory path/to/package` for a subdirectory and `--module path/to/rebuilt.wasm` to replace the upstream binary. Staging downloads files at the pinned revision without running upstream build scripts. Check the resulting diff and SHA-256. Submit the updated index and module together in a PR targeting `pL2`. CI checks consistency and package validity. Human review is required to establish provenance and approve behavior.

The app trusts the public `pL2/catalog/` tree. Restrict write access and protect that branch with required reviews. Merging publishes the snapshot without rebuilding the editor. GitHub caching can delay visibility. The editor downloads a module only on request, verifies its digest and installs it disabled. Users approve permissions separately. Changes in the upstream repository do not affect a published snapshot.

To withdraw a listing, run `python3 tools/community-catalog.py remove PLUGIN_ID` and review the diff. Remove unreferenced binaries separately, especially when withdrawing unsafe packages. Cached lists may persist until refresh. Withdrawal does not uninstall existing copies. The index supports up to 256 entries and 4 MiB total.
