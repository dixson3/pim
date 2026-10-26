---
type: Evidence
okf_spec: OKF-PLAN
description: Manifest of verbatim bd 1.3.1 help captures used as the scanner's command vocabulary.
---
# bd 1.3.1 help captures

Each file is the verbatim `--help` output of one bd 1.3.1 command, used by `probes/scan_call_sites.py`
as the command/subcommand vocabulary (bundle-root paths). The captures were first retained as
`<name>.txt`. In the portability repair of 2026-10-25 each was re-represented, without editing, as
`<name>.md`: OKF frontmatter, a header, and the original bytes inside a `text` fence (rule and
verifier: `probes/verbatim.py`). The yf-plan audit exempts fenced code from its dangling-reference
scan. Two captures contain bd's own documentation examples, `/home/user/.beads-dolt/myproject`
(`bd dolt --help`) and `../other-repo` (`bd repo --help`); these are bd's text, not host paths or
bundle references.

Verification: `probes/test_verbatim.py` re-derives every original from its wrapper and checks the
sha256 below, which equals the sha256 of the original `.txt` file measured before conversion.

| Wrapper | Command | Original sha256 |
| :-- | :-- | :-- |
| `bd--help.md` | `bd --help` | `dfad77557738e623ec1bd883f001c6e109d53305dfe1a68526b907924ea0a6b9` |
| `bd-admin--help.md` | `bd admin --help` | `09411b78b40511e72c2118e0d80dcc7f7312121ac02928c3848cd1ffa7d1c36d` |
| `bd-audit--help.md` | `bd audit --help` | `1a6af5f44493e7ca88eda61ab2b921ebcf35bfa33c8bf9dcccabff545410ff16` |
| `bd-backup--help.md` | `bd backup --help` | `eba26560b210a315a39826fb9aa988fa01557a2181001c1840771ac96a9505fb` |
| `bd-comments--help.md` | `bd comments --help` | `8b738d42548e2b31fd8196505fabcfd1aeb81419c4d741a99b52d0a81943c42f` |
| `bd-config--help.md` | `bd config --help` | `514a450ec4554298db42c3c9e944949b47804fdccc333465de9849b60e93659c` |
| `bd-dep--help.md` | `bd dep --help` | `eb0c228b258fd5586976788f03af4fd108fd437595f495486ce2952ced32ec05` |
| `bd-dolt--help.md` | `bd dolt --help` | `ca8bc094d5e9a785d0911677d88ff8fc61f07bff4d06793a3b0ff1b5b7b03f9c` |
| `bd-epic--help.md` | `bd epic --help` | `ea10391057278b5015224517ac57735c5e7eeb1fc88a4f77e603e783d7ec8a5f` |
| `bd-federation--help.md` | `bd federation --help` | `376062df6dba18dfb8c7278841809f75446c87ff1339d978cfe9c9d511155b9a` |
| `bd-formula--help.md` | `bd formula --help` | `91c3564fcb99e9af2b8e8c82920efb78f47d06e1bc602bc5732f0c6a9b0dca15` |
| `bd-gate--help.md` | `bd gate --help` | `0bfc8a756cdbc63633fced4c4b19911a3f97e0f7d0a3948eab0dabdcfbad1760` |
| `bd-hooks--help.md` | `bd hooks --help` | `a478a3d6992b695494b28d3e47e61899d6e25125282d5738333bd5e29e885df4` |
| `bd-kv--help.md` | `bd kv --help` | `f20c403ca3418d7f2c6db1f2bdc599881e1c4edad93a576319c2aa8f971928a6` |
| `bd-label--help.md` | `bd label --help` | `d86910ffe3bdc2235ff45c1da9cb4167865a19ab4f2d5180a722187fa32237bb` |
| `bd-merge-slot--help.md` | `bd merge-slot --help` | `95316240dbf2abb6dc658457784dbfc17771df03cf84f829ddbc7e8f138375e2` |
| `bd-migrate--help.md` | `bd migrate --help` | `b588bb31350bee6644f352f9849ae1f7804e69b3235a0377e9314b9f2057b242` |
| `bd-mol--help.md` | `bd mol --help` | `504dc5c0d9ac8053664d930b04e38d7a708679ff0ea3b0ef2a39122cc2e1a91d` |
| `bd-repo--help.md` | `bd repo --help` | `a03390654815ab781d0e5b4ccc71ecb139ac49a655c839f1ef636e0e53c3a2ac` |
| `bd-rules--help.md` | `bd rules --help` | `a78d367f8814326191fce1561205dd3250b9f928e3e93d31a68bd0170de3138d` |
| `bd-setup--help.md` | `bd setup --help` | `1ff456b4741ddd7d918aae09745ca1c3bb0c15b697f2868ea9e3cb19908514db` |
| `bd-swarm--help.md` | `bd swarm --help` | `f419e847f04b78f59fda8534fb90a325bb0cc506ce94ce337e19afec93ef7345` |
| `bd-vc--help.md` | `bd vc --help` | `d546ba2f65b192a0a682dba63b35b979fd5cc3453b7bf3dc46f6705e62b07661` |
| `bd-worktree--help.md` | `bd worktree --help` | `a014191eb1d4c8c03b42e3d61b813e428f295129cad2873164e5b3824e74e809` |
| `cmd-batch--help.md` | `bd batch --help` | `dd35e587032a7bb99ce25c0fb34689f9d96dc94ae994265cf57aa194277360ae` |
| `cmd-children--help.md` | `bd children --help` | `d460d146b3178addc753580160b9fa083840f8a215e4b212be0d34092b76f3a1` |
| `cmd-close--help.md` | `bd close --help` | `8a9982220de9d3e872c0f2ae49ee00b5227b7edc274c100a61a1a01c4365aa70` |
| `cmd-config-get--help.md` | `bd config get --help` | `1acaf856f80a1eaa169a4b2a9b86127498c5368ec2b638f91355c8088b06f828` |
| `cmd-create--help.md` | `bd create --help` | `84ceba7a23d671e03df858e857845d819b6c91e1ffd07d0583bdc918aa727465` |
| `cmd-delete--help.md` | `bd delete --help` | `1a47ab708c6c14e24b2f8c1dfb59aef64c007dd880f12144fb91bf09c2113e05` |
| `cmd-dep-add--help.md` | `bd dep add --help` | `9a8cb6a79941a830b054c084c5ac57e2e06ae0841551b21c755a286fda177211` |
| `cmd-dep-cycles--help.md` | `bd dep cycles --help` | `5b4b4c6cb60efbe58c180469473ca78f225573d40a34a851372bf9adc5f161b2` |
| `cmd-dep-list--help.md` | `bd dep list --help` | `5c74d26b18483ca500cd35869f84131bad79deb4c0773446a5799e3bc30c23c8` |
| `cmd-dep-remove--help.md` | `bd dep remove --help` | `dade99bab8bdadb21e15d0284456bf68b27d6b4478cfc2332797b54ff85c525c` |
| `cmd-epic-close-eligible--help.md` | `bd epic close-eligible --help` | `174b2d7ddefe3690f5fdb53b01061772d0ad88c0e2556064c74d1557a5b5d179` |
| `cmd-export--help.md` | `bd export --help` | `e5504f1fa1c46653837f2f07dbef7169707dffcb2e9799446ac3471639bc82a2` |
| `cmd-formula-list--help.md` | `bd formula list --help` | `f655d8ed55a3ac3da41a86dd3cdf5b7a0717a02344a46939fa61e208c81f7034` |
| `cmd-formula-show--help.md` | `bd formula show --help` | `b95cf93065cb9c4ca324830c12d9654c2def100df0b4c4fd10a929692bb30fa1` |
| `cmd-gate-create--help.md` | `bd gate create --help` | `57dbc60941726d3d7d48c98b9409ddf22382c01ca3eb6aad0c7eb0989d69e0ba` |
| `cmd-gate-list--help.md` | `bd gate list --help` | `96d816048bd36c838233d3be23d3805dc19387715736a3cb658abbda18151858` |
| `cmd-gate-resolve--help.md` | `bd gate resolve --help` | `098560f3fe9022eac22286a06d75ec52a9cc3fc174a44a596fd1288dad072484` |
| `cmd-list--help.md` | `bd list --help` | `135fdfddf72c5c16404759b68eb6b27c0d62b2842cdbb5f196cc50963c3d3545` |
| `cmd-mol-burn--help.md` | `bd mol burn --help` | `29036e9e96426041ef145c8add796adada36cfd167b1be8f6bcadae68ab179ef` |
| `cmd-mol-pour--help.md` | `bd mol pour --help` | `ace64b13a594369b3b579e0ab07e551a748f3c731700f6d1f03d5983adbf2c77` |
| `cmd-mol-wisp--help.md` | `bd mol wisp --help` | `c50427c1c4d5da0df04614e06ffa9f0edcc94d3c30df472d2efeca3f843fcb18` |
| `cmd-ready--help.md` | `bd ready --help` | `49a9904b9b4b9a983a3af36c947fc94ff67bc0391705494b18eb599d9b55ed03` |
| `cmd-reopen--help.md` | `bd reopen --help` | `587476d0d188fee15c83da8377d6ba1bc1ea8045f6c4e9168b87b4ad87ffc566` |
| `cmd-show--help.md` | `bd show --help` | `feccb0abd468724b5c9c0e0dcdb1c1518408759251a217141ff996f2643aa9b0` |
| `cmd-status--help.md` | `bd status --help` | `316e0ae18231ab5ff395a92690552e3282e57fb16dc3f2a3b984a9914c24192d` |
| `cmd-update--help.md` | `bd update --help` | `1428e04018db2ca649c221374f1220c066e3f39b0e6ef86aea3aabc2b7b0d5f0` |
| `cmd-where--help.md` | `bd where --help` | `9090f26b1e11fe4022b65de25d07d38a91a4bb2fcd892d6c76cabf639fad38b6` |
