# repo-policy

Fails a build when a repository contains comments, Python, or a TypeScript config that is not fully strict. Bare machine directives (shebangs, `shellcheck disable=`, `eslint-disable-next-line`, `zizmor: ignore[]`, `@__PURE__`) are allowed.

Run it from a build script, so `cargo check`, clippy and every image build enforce it:

```rust
fn main() {
    repo_policy::enforce(std::path::Path::new(env!("CARGO_MANIFEST_DIR")));
}
```

Turn the default features off there: `repo-policy = { git = "…", rev = "…", default-features = false }`. That leaves out `strip` and its second parser.

Or from the command line:

```sh
repo-policy check [DIR]
repo-policy summary [DIR]
repo-policy strip [DIR]
```

Files come from git, honouring `.gitignore`. Where there is no `.git`, as in an image build, the tree is walked with the same ignore rules. Committed `node_modules` are rejected.

`strip` removes comments and refuses any file where the remaining code would change, where doc comments become help or schema text, where a doc comment holds a doctest, or where SQL migrations may be checksummed.

Optional `repo-policy.toml` at the root:

```toml
exclude = ["vendor/", "generated.rs"]
forbid_extensions = ["sh", "js"]
allow_python = ["image/"]
```

## Publishing to a deploy branch

`deploy-branch` is a GitHub action for repositories that Argo CD deploys. After an image is pushed, it renders a kustomize directory with that image pinned by digest and pushes the result, with the source commit, to a branch. It fails if any image in the manifests is not the published one, and never replaces a deployed commit with one that does not contain it.

```yaml
- uses: actions/checkout@<commit>
  with:
    fetch-depth: 0
- uses: Appsynergy-io/repo-policy/deploy-branch@<commit>
  with:
    image: ghcr.io/example/app
    digest: ${{ needs.publish.outputs.digest }}
    commit: ${{ github.sha }}
```

The job needs `contents: write`.
