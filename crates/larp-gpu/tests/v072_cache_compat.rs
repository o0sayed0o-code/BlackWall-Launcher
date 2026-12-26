//! Release guard for v0.7.2 (eeb86ae). Run after building larp with the release DXC.
//! Set BLACKWALL_SHADER_REPLACE_DIR to check a staged package instead of the build tree.
//! Before building, use `-- --skip shipped_replacements` to check just the source invariants.
//! A new executable still changes the manifest identity. These checks guard the
//! formats and key inputs, not actual driver acceptance or a warm launch.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

include!("../src/retired_shaders.rs");

const SHADER: &str = include_str!("../src/shader_cache.rs");
const MANIFEST: &str = include_str!("../src/pipeline/manifest.rs");
const BLOBS: &str = include_str!("../src/pipeline/blobs.rs");
const CREATED: &str = include_str!("../src/pipeline/created.rs");
const SAMPLERS: &str = include_str!("../src/pipeline/samplers.rs");
const MAKE: &str = include_str!("../src/pipeline/make.rs");
const HOST: &str = include_str!("../src/pipeline/host.rs");

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
}

#[test]
fn disk_formats() {
    for (source, declaration) in [
        (SHADER, r#"const MAGIC: &[u8; 4] = b"VSH5";"#),
        (SHADER, "CacheKey::for_version(id, 2, &input)"),
        (
            MANIFEST,
            r#"const FILE_PREFIX: &str = "warm-manifest-v2-";"#,
        ),
        (MANIFEST, r#"const MAGIC: &[u8; 8] = b"VICMAN02";"#),
        (MANIFEST, r#"const VERSION: &[u8] = b"warm-manifest-v2";"#),
        (MANIFEST, "const IDENTITY: usize = 32;"),
        (MANIFEST, "const HEADER: usize = MAGIC.len() + IDENTITY;"),
        (MANIFEST, "const RECORD: usize = 32;"),
        (BLOBS, r#"const TAG: &[u8; 8] = b"VICBLOB1";"#),
        (BLOBS, "const HEADER: usize = 8 + 8 + 16;"),
        (CREATED, r#"const TAG: &[u8; 8] = b"VICPSOS1";"#),
        (CREATED, r#"const SHADERS_TAG: &[u8; 8] = b"VICPSHD1";"#),
        (
            CREATED,
            r#"const STAGES: [&str; 8] = ["vertex", "pixel", "domain", "hull", "geometry", "compute", "amplification", "mesh"];"#,
        ),
        (SAMPLERS, "const GENERATION: u32 = 1;"),
        (
            HOST,
            "Version: windows::Win32::Graphics::Direct3D12::D3D_ROOT_SIGNATURE_VERSION_1_1,",
        ),
    ] {
        assert!(
            source.lines().any(|line| line.trim() == declaration),
            "changed v0.7.2 declaration: {declaration}"
        );
    }
    let key = larp_pipeline::CacheKey::for_version("shader.dxil", 2, b"v072");
    assert_eq!(
        key.to_hex(),
        "0c0ea0fe3bb6cd93cb1ae92edfbc83b044a9e31106b0912894c3b327ae465a83"
    );
}

// Conservative source snapshots. Normalize checkout line endings and frame
// inputs separately so moving bytes from one input to the next is visible.
fn pin(label: &str, inputs: impl IntoIterator<Item = impl AsRef<str>>, expected: &str) {
    let mut hash = blake3::Hasher::new();
    for input in inputs {
        let text = input.as_ref().replace("\r\n", "\n");
        hash.update(&(text.len() as u64).to_le_bytes());
        hash.update(text.as_bytes());
    }
    let actual = hash.finalize().to_hex();
    assert_eq!(actual.as_str(), expected, "{label} changed since v0.7.2");
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            paths.extend(files(&entry.path()));
        } else {
            paths.push(entry.path());
        }
    }
    paths.sort();
    paths
}

#[test]
fn translation_inputs() {
    // build() hashes both the translator and shader_cache.rs itself.
    pin(
        "translator",
        larp_shader::sources().iter().copied().chain([SHADER]),
        "aba1603635fa847a1d9eab5da26648e0e869f393133aea6599a73d11b53b8bba",
    );
    // Per-program rules are deliberately excluded from sources().
    let src = repo().join("crates/larp-shader/src/emit");
    let rules = files(&src.join("by_hash"))
        .into_iter()
        .filter(|path| {
            path.extension().is_some_and(|e| e == "rs")
                && !path.ends_with("reflection_tests.rs")
                && !path.ends_with("sun_tile_tests.rs")
        })
        .chain([src.join("sites/table.rs")])
        .map(|path| fs::read_to_string(path).unwrap());
    pin(
        "per-program rules",
        rules,
        "898772a691410a2ce5cb5b6f1a71c9db34112bf012cab12c413baccec665b071",
    );
}

// The private key builders have no single version number. Limit the snapshots
// to the relevant sections so e.g. changing the worker queue stays possible.
fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let from = source
        .find(start)
        .unwrap_or_else(|| panic!("missing {start}"));
    source[from..]
        .split_once(end)
        .unwrap_or_else(|| panic!("missing {end} after {start}"))
        .0
        .trim_end_matches('\r')
}

#[test]
fn pipeline_keys() {
    pin(
        "warm identity",
        [
            section(MANIFEST, "impl Parts {", "fn exe_hash()"),
            section(
                include_str!("../src/shader_replace.rs"),
                "pub(crate) fn identity()",
                "fn folder()",
            ),
        ],
        "094189f202fbbfdb46989bfc2d258dd5c6ed4f1ef308f6432bfe4c5120dbb3f1",
    );
    pin(
        "pipeline keys",
        [
            section(MAKE, "pub(crate) fn key_of", "\n}"),
            section(MAKE, "fn quad_key(", "\n}"),
            section(BLOBS, "pub(crate) fn name(", "\n}"),
            section(BLOBS, "fn path_of(", "\n}"),
            section(CREATED, "const FILE:", "const STAGES:").trim(),
            section(HOST, "pub(crate) fn describe(", "#[cfg(test)]"),
        ],
        "3f88bd2a41c58cf2603f4537b4f6b412052103f0639891dc9adc1b25206f0fc0",
    );
    // Stage selection, shared SRVs and descriptor flags affect the serialized
    // root even before the first root parameter is pushed. Start at fn build(
    // because HostPipeline::new intentionally routes only the two NVIDIA
    // sun-tile compute shaders to lean=true without altering fn build or any
    // other pipeline's root signature or blob key.
    pin(
        "root signature and blob inputs",
        [
            section(HOST, "const RECTANGLES:", "pub(crate) struct Stage"),
            section(HOST, "pub(crate) fn table_srv_range_flags(", "\n}"),
            section(HOST, "fn build(", "let make = |desc:"),
            section(HOST, "fn code_bytes", "\n#[cfg(test)]"),
        ],
        "2db24ab6b9c578f2bef43044a744bf9f8885f3d6af634f52947f96402f68a82c",
    );
    // Include the conversion both to and from sampler words, as well as
    // the ordered table and the places appended to the serialized root.
    pin(
        "static sampler encoding",
        [section(SAMPLERS, "type Words =", "\n#[cfg(test)]")],
        "f99588b336a0e6b8f8b66db2048ef456994e962af844fb600fd60c07dd059fa1",
    );
    // Identical keys still miss if the host bucket or payload format moves.
    pin(
        "pipeline blob directory and payload",
        [
            section(
                BLOBS,
                "pub fn use_pipeline_cache(",
                "pub(crate) fn save_created(",
            ),
            section(BLOBS, "const TAG:", "fn hex_pair("),
        ],
        "5fd62137430a8b0d9804e5d61106493350da9db0e39b9e329d18a59fd6d8c074",
    );
}

#[test]
fn replacement_inputs() {
    // A stale build tree must not hide a source edit, addition or removal.
    let dir = repo().join("shaders/replace");
    let sources = files(&dir)
        .into_iter()
        .filter(|path| path.extension().is_some_and(|e| e != "md"))
        .flat_map(|path| {
            [
                path.strip_prefix(&dir)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace('\\', "/"),
                fs::read_to_string(path).unwrap(),
            ]
        });
    let build = include_str!("../../../apps/larp/build.rs");
    pin(
        "replacement sources and compiler options",
        sources.chain([
            section(build, "const STAGES:", "fn modified(").to_owned(),
            section(build, "fn compile(", "fn stage_replacements(").to_owned(),
            section(build, "fn replacements()", "compile_pending(jobs,").to_owned(),
        ]),
        "051bc2259ba6bf6cc606f3bbad8df2905b516d62534e83bbc5e7d14d047ce944",
    );
}

// larp-gpu has no SHA-256 dependency. Use one batch of the platform's
// checksum tool, with file names passed as data, never as shell code.
fn sha256(dir: &Path, names: &[String]) -> Vec<String> {
    #[cfg(windows)]
    let output = Command::new("powershell.exe")
        .current_dir(dir)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r#"$ErrorActionPreference = 'Stop'
            foreach ($name in $env:BLACKWALL_HASH_FILES.Split('|')) {
                (Get-FileHash -LiteralPath $name -Algorithm SHA256).Hash.ToLowerInvariant()
            }"#,
        ])
        .env("BLACKWALL_HASH_FILES", names.join("|"))
        .output()
        .unwrap();
    #[cfg(not(windows))]
    let output = Command::new("sha256sum")
        .current_dir(dir)
        .arg("--")
        .args(names)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let hashes: Vec<_> = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .map(|line| line.split_whitespace().next().unwrap().to_owned())
        .collect();
    assert_eq!(hashes.len(), names.len());
    hashes
}

#[test]
fn shipped_replacements() {
    let package = std::env::var_os("BLACKWALL_SHADER_REPLACE_DIR");
    let dir = package
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| repo().join("target/shader-replace"));
    assert!(
        dir.is_dir(),
        "missing {}: build larp first or set BLACKWALL_SHADER_REPLACE_DIR to a staged shader-replace folder",
        dir.display()
    );
    let expected: BTreeMap<_, _> = SHA256SUMS
        .lines()
        .map(|line| {
            let (digest, name) = line.split_once("  ").unwrap();
            (name, digest)
        })
        .collect();
    assert_eq!(expected.len(), 182);
    let mut names = Vec::new();
    for path in files(&dir) {
        let name = path
            .strip_prefix(&dir)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        let Some((stem, ext)) = name.rsplit_once('.') else {
            continue;
        };
        if !matches!(
            ext.to_ascii_lowercase().as_str(),
            "dxil" | "views" | "interface" | "cbvs" | "srvs" | "tsrvs" | "tuavs"
        ) {
            continue;
        }
        // apps/larp builds retired shaders too. Only the packager excludes them.
        if package.is_none() && RETIRED.contains(&stem) {
            continue;
        }
        assert!(
            expected.contains_key(name.as_str()),
            "unexpected replacement: {name}"
        );
        names.push(name);
    }
    names.sort();
    for name in expected.keys() {
        assert!(
            names.binary_search_by(|s| s.as_str().cmp(name)).is_ok(),
            "missing replacement: {name}"
        );
    }
    for (name, digest) in names.iter().zip(sha256(&dir, &names)) {
        assert_eq!(
            digest,
            expected[name.as_str()],
            "v0.7.2 SHA-256 mismatch: {name}"
        );
    }
}

// Black Wall v1.0.0 compiled replacement shaders (Windows SDK 10.0.22621.0 DXC 1.6.2112.16).
const SHA256SUMS: &str = "\
f7c946a4117e8cbed0be09be3b49cbd21ba234f88ecc067a7e9aadfa61db069b  002e93a6cc2aa355.compute.dxil
6966a9bf74af8a97bd952c3130005f3454dd7bbd10531dcb146c7825ef1fa9b4  002e93a6cc2aa355.compute.interface
0694d3cf4d668885086090694e2df4e54acd1b50ec8faba2c91b3738da7bc890  002e93a6cc2aa355.compute.views
874bdbfff08e32f99cdc7fff9c9a411688cb602c186cefb5a887a6e1f591f77b  02737aba304c298a.compute.dxil
5ce5d266ed52f99f228d49938d7b7ce23511aac1b999d70ef44da85c6875dac6  02737aba304c298a.compute.views
7a9327cdcaf480706ad1e3f6a25129a8a8f9d0e8f70f5fbc318d51dd111a3345  07c93bfb77fecebb.compute.dxil
5e27d940fcf62c283b5940330170041d732a099b5198be6e5400b9c504d07553  07c93bfb77fecebb.compute.interface
def182a6eccc4e230efbaf5463da4a40246a70b6c93b20ac5d0b555c10354979  07c93bfb77fecebb.compute.views
60ab6cb043be9bd7ca7a57fa314b3e15733d785cfa9edb8656bfbc99df441735  07fb4c723c4241ed.compute.dxil
9ae81a583bd02038276919fa5306176cb32543f465593a35b0caaa20fe898801  0873f80dd84a3c5c.compute.dxil
dccf0ad09ae51baa5e15b6336ed72ff4a5e480ee2f0669b3011af419f1b98402  0873f80dd84a3c5c.compute.views
b811673564eba230ee7455f05e545eefef8b431ecf2179328ad90e15fe1dadc6  08e50a381bf0a55d.compute.dxil
f40ebddba940798f8261f5fa5d2dd8cf55d44acf88462ae315874ff92292d0b3  08e50a381bf0a55d.compute.views
79eef2ea393f50ac2de6323d2efcb98bb6e72f28db8e47d8335b3fc8d4bcadd0  0908c3a85098c08c.compute.dxil
e2d5e3d2ab1b47c8519a4a5e310bb06855d9fcb64954f96507aaad6577ca5f71  0aa7934094794dbf.compute.dxil
765a0af0e9679c98b0264f05b46da6f1d23aa5a7af4f2ecdc21048ef90dafd93  0e64f14fae060d04.compute.dxil
bed308a782cc550eec2139e6a168f1201505b37232a5c4c8783c153dd0a4c4d5  0e64f14fae060d04.compute.interface
07a6a56ef8081fedb054154abc5caa90debfe3db377e2ce1dbcb694e95f736ca  0e64f14fae060d04.compute.views
7a37c7b4b7a782b36e3f111bdf83027ea9c77118e13550c57ff39888b9d69d58  0f9382de73901605.compute.dxil
cd835a6f6753c9e4edc8c671e444c5be1012a85f81baf7639278b6d9259a72eb  0f9382de73901605.compute.views
7fe5dae252b58cbcab2bcd2893157ba0a57364c6234cb49080e453f05807b7b6  0fa0a1fcb90a8d21.compute.dxil
da249b45f77f4bec799b31f06db0c1763697c90305970e0c272b056541a00d7c  0fa0a1fcb90a8d21.compute.views
4fa917d9da626594e72a7cbc8e9247507b5179d5bc0686f16e685ecc00feaa55  1250dc0656b3c091.compute.dxil
de73eaa758fad2c0e4a55e0d39a3d5f29932c0fc0d3899e7a1b2feaba2c36670  1250dc0656b3c091.compute.views
cc689b4ddf144cef968c50637307d572dca8928feedaa4b45d962a5cbfbb4937  136986812880cead.compute.dxil
a30f82d0fa0e2d23fa109557df189bf053021e435dba2ab59e5105c699e1e49d  17829ac71aab4e8d.compute.dxil
755be56bd17ca178df03d5068a82e7f871e97553f6c9e0f93ed046d3606bcaa4  17829ac71aab4e8d.compute.views
016a3df7f9fb785c012746f26a97cbbe731e20153f6882c8309a7793adca2325  191ecaed66eea3b1.compute.dxil
16e3fb23140db9e4574dae0c4d26cda01281f9333f09db15ad3406f96967dd39  1aa247ed3653b616.compute.dxil
c6c25b7622c0a9bb2a46bb65a69ca7f4bb9658c4f3b800b9bae11f60c38c737e  1f1fbd86759b3da2.compute.dxil
9f36d638b0b6a9691e9fa3c9cf911b54d2c3ae6aaa1f7eb187a360083a9df584  221925bf9ed4e06e.compute.dxil
e990425751e47790bf2cb141915968e58618f37954592c3634a953274b171e2c  221925bf9ed4e06e.compute.views
1ce0ca73c2525aa975690d21731c737b88754cbae15b5744571a90a127f8e319  22f3f0f74693bff9.compute.dxil
257b11f2c30b0edeee9606422e3d0c02f6c10469db7b9e707dd3c5d12ebc7090  22f3f0f74693bff9.compute.views
aa31957c4039cbbfd87b37049240a85d2f0cb8b704e687e9accd9c22bebd8868  2561af9577c47289.compute.dxil
3ab6ba2d15c3b19de301ab737c06395931cfcd616b697560b2a1f87d7156713c  2dc364df5d3278b8.compute.cbvs
9a662bdb9c9da9d0d78c4f6b9fe3736fededdb469e905ffd6dcadc0496eee214  2dc364df5d3278b8.compute.dxil
f9fa7c5a957679e82bbc71c58876bb8aa4f77ad3f1ff15df305e053498db89aa  2dc364df5d3278b8.compute.srvs
e8a9e9e7c187d46b2fd4f1fe833448801e9fb10c3f51ab1284d0fe11795fd96a  2dc364df5d3278b8.compute.tsrvs
b6278e47bf62a41455afea4ff537355986365a4b1d62f0801f4f44d2ce79db51  2dc364df5d3278b8.compute.tuavs
0d552db1ae21ce4ccc113787ee91c3a29f7c5b1c0365fd937683c82bdf089f11  306e8053bb5c7b83.compute.dxil
559c0dc4c830eb3d4d08bcc072edd826633972a4d6e44e99d4c0436d274b221f  306e8053bb5c7b83.compute.views
33ea38678d3f33b82d5ab71d9b4ad3fad8e92743b756beca592685cb5aaf84a6  32ed072b9f845048.compute.dxil
fd77e535ebd0d5b9ff4979196d2648489921e3d2dfe803ebb327f0327de49d71  32ed072b9f845048.compute.views
263fe8a1076c8d02e4884568126f944bfd40fb252230d5fa1d3b25fc730a74e5  34fb51b8a0312e82.compute.cbvs
976f0e692e29502323fe5449f026b58afe96bdf821b5bb9aa86edff991481a5f  34fb51b8a0312e82.compute.dxil
588c9d502849876853d5342914ab70ed92d6b79eadc9757433ea4cc6d158b8e6  34fb51b8a0312e82.compute.srvs
a4bf2c4862347108f0b6d3149dfb6c23be10d8b5634a5b20383949e820c53307  34fb51b8a0312e82.compute.tsrvs
791a1e13ffb5dc1779fd1480c9444c4b10ea13feec9fbbf81265b21c74c3cdcc  34fb51b8a0312e82.compute.tuavs
3fae4fc5bda8f46360e317b164ba4bf0f8b6a43249cdc9b95e81f462ff9c39d6  3592426e3e9142d8.compute.dxil
a68d650b56dc0c9e07602d5956bf2a01d938e40254231dc3771727634b3d08e0  3592426e3e9142d8.compute.views
c1ae191e8a944dddffc83d1435a2f71ba6a023f77a6cadc5af6a39230777772c  36f04a4ed0ad1d9b.compute.dxil
9f7d6e95ea1400b4df9bb9795394dedf86ee5e64a3c9e9335efb9ab1be4ba45b  36f04a4ed0ad1d9b.compute.views
5b0850b23c92e9968e769cdbb6d6aa1c96e09d3a469a93fbcfc76ea51969bcad  381ef16494cc782d.compute.dxil
81aec84ef1ad0581d8176ffb27f2a625181fe34339918fa1a31140bbc3aa995d  381ef16494cc782d.compute.views
47300673ee1873cbfc6558858ef76fd614df748df0b44525cc09efec9b228eff  3adb6fc86da11a5b.compute.dxil
9a7d6f30c5e89433516bcf11dc51f94955c97702dae1ed276dd78b860bbc3f32  3adb6fc86da11a5b.compute.views
0a239b99a95ddde781fb51a3b0ff079f8668364865ee2c53a284820884b5e09f  3d121c93c7f9a057.compute.dxil
39bd22beeb4c3b6dfaa66ff3dc6b478ad8a2dd0c3b4fde249dc38d1798dbbbbe  3d121c93c7f9a057.compute.views
bc38c8b8aadaa09e297c8048da75443c72ebb849291c005855c2790da94c9ef5  41d9434155880e8a.compute.dxil
c3a36e4999f2fa3c5f1a5836d523b9a617403ba7e40a1c8849f2bde9c2f3e069  41d9434155880e8a.compute.views
66410effe614279d7cdc07e64c030c53ac5c7d76a260d353f93871ae04230264  43ce3255529b200a.compute.dxil
950eb83d8833d2d9ace127d29a81100451d974b85caf1a12cd3c9cda020207bf  43ce3255529b200a.compute.views
9ec7d1ace89a494807262a4cda5fa61007c37368acd19ba930e533dd122c738e  47c46db387f30d7e.compute.dxil
060fa5c40fcf96c6e182d1faf2f86309e30d496d0a2b9a2bc4d99f86f90d0ba2  47c46db387f30d7e.compute.views
35fc1910dfd765a3946fa5371c5d34a5afdb0fc18ed1507122228de1ecd8fb4d  4e816e1ef600ddcf.compute.dxil
8cfd2807ff00c3ec4d7e7eeac31ac2e2f60d720d7e126a84ea4381b4167d18dc  4e816e1ef600ddcf.compute.views
86a1a2c755e7e23be3dbd7794cc71832f191dbc57a18287ad2a028810010350e  51ada146938b49a2.compute.dxil
dccf0ad09ae51baa5e15b6336ed72ff4a5e480ee2f0669b3011af419f1b98402  51ada146938b49a2.compute.views
fa67d7900c3d429354a0c541545e65058a57ecaac18040bfc6773ba16004451f  534b3645dd344ab2.compute.dxil
438a1cdb9f3964b50effc31dec12a5856c493d50bd919e023ae981f6eee15399  534b3645dd344ab2.compute.views
e24b730a4d89f0d065d6bca84f371aef851ac2b80a46ea97833e1cc70eda4a48  559d9f0184e15fe3.compute.dxil
eb8231d2dc6b47f5878dba9e47ebdedfca2d9098c8f73d0d1f351effd825d790  559d9f0184e15fe3.compute.views
dbe4bd5944bf1cf39e6864ea394b008ab351e47e206a72f9a3362e6e128b2da7  5f13c9550dc4ab39.compute.dxil
3369e75620ab7bc3534e6e47df2dc0c04177ef81795b969a182a17cd50ec2799  5f13c9550dc4ab39.compute.views
1e9ad04a9e96c763af28e195321ad1bfb3092cd86ff6b039586cf96bb3448a9c  645f920002a6a43f.compute.dxil
2212f5068355d78f487bd3cef85fa88228656504306e7a69de30b790b6693549  645f920002a6a43f.compute.views
840d0d65fe200964c65f96e33684b21d2650bec7c7f52f833de2fd44970cf512  6871d6e4b3ac9a10.compute.dxil
64cc80345dc8dc0bef57f51ebb39e47a20cc9c3b4a052ef6a0481a01a87e85be  693d1d787d4a22eb.compute.dxil
3110bc3c3d0a6b2a78599f0fd0a476da24417e9f7ddd08ca7890d584210d67e1  693d1d787d4a22eb.compute.views
a926fc0e0ac4d45f8c2ddfcebcc7cad179902fd3517706b008a1aedc9ce94a22  6d7fe7745ab9c6d8.compute.dxil
0becc4dda929ecae4474756eab4eb6f1490df9c5512cf67afcd3956db236ac05  6d7fe7745ab9c6d8.compute.views
6b21ebe81faa40d3cbeb49a3f47af91c2b72a3d75d14da22d497e4b669ce7322  7c1419b5888b6d38.compute.dxil
c68d37159eb7deb25954f8e92ef289d7070dab7500cef078f9763b501593a3c2  7c649c422f6208e4.pixel.dxil
e313b9b7b2887d1a8628dbf52ce190197303e777200aa2b8c4235efb0c9f450e  7ec122fc9eedf367.compute.dxil
b6b2ed92e901bf81a8a688cde2caa07ec55b37f09cdb3887fd0e33c59fbe30f7  7ec122fc9eedf367.compute.views
df627c7f17423b102b75d02047ad49f7774b7bc38912f9866ac1400ab2ae2911  813783478ebb80e6.compute.dxil
a5b0a7ef1da45cde0399b4eaff2c654e2c3dd583b5571698abe014867b2d18fa  813783478ebb80e6.compute.views
f633aaf9c9a3c30c06a3ba9dcf42cc8594a7ad9043b2e7c7e90833b0cc41bd08  881646f629ed5b13.compute.dxil
ff9e5c562d38e404780e46b3da5757695d3939524f32087eaba5875f23a824f7  881646f629ed5b13.compute.views
61a73d02232cbd9a864436b37873b99d7d0b41ce1011219a0f8e6972f8eea935  8e5d070d8d4793ea.compute.dxil
a81f22f176a967040b0cf3218035a6033b7d8bd52f5312cb840a65e0a6623426  8e5d070d8d4793ea.compute.views
13f32f4400b35abb23781e12d6f7e8cfa55464466c15c93a274c12e2b1f7995e  926c46bab3b86bd6.compute.dxil
07aa70956a08631f1ce8e2aa4c8352ee5bfb309f9b818f29bbf1ac5cd010a481  940c2635dc1312f4.compute.cbvs
5bce9ed7b4e8e99c645999b51d68b86647c4eb29235fd06ac82fc796e4b8c7a8  940c2635dc1312f4.compute.dxil
4c37b06ab9fbcfd276dd1d231f4faf84997cb55a5f8384b83c6672dc1a092335  940c2635dc1312f4.compute.srvs
67fa050f4c5b80605847cb8bf75989ae891544a183954f973f3f8874d55bd1b6  940c2635dc1312f4.compute.tsrvs
feac2e1a39a8ffdb4d10c533a45143e5dd6925b659978bb669379ed3e47e564a  940c2635dc1312f4.compute.tuavs
1d6baef532e9d713d5a9377861199c08fb36760d74abdc30d6917b9c261654a3  96ccb14ef981fd85.compute.dxil
25677f5d15a51a38a087ef2beb41d4466366f3b941ed3aa2156753c18452d154  96ccb14ef981fd85.compute.interface
c169b8c3c33f97d77cbe8df831bf2571ffb8859ad72f345a0f603f37ed197c7d  96ccb14ef981fd85.compute.views
271f9238ca097783951dca9d37099924b240eabf0d53bb4b80782597965faf35  9701445db7a7e2f9.compute.dxil
1e9a33983fcabb6cbd822feb4c5060d66d1cfa9cbf01db4bb8b84687cbd0cd42  9701445db7a7e2f9.compute.views
f7b4b5b17dbd307c061820ec59abc02edd2282a0cce3c21d4add91dc6f61add3  9ac4b1d124bf5473.compute.dxil
dfe1e22d022d76d22a95529637510e5bbd9d40fa6d9e657c217ba37736560196  9ac4b1d124bf5473.compute.views
874852e1e927178ff5e8d8e0c11a29f157ad3e94b8df3ebd3e5fea2f1460d9d4  9ad3577822ed8af2.compute.dxil
17d3659c4770899d12def69ca7b7795156439bacae4c65df6ff1a0669914f745  9ad3577822ed8af2.compute.views
1b4c0afc3cbafd3833ff2cfa4963104b4a3cd4881a361f624e1402820fb8b8df  a10179ab7eda0dc3.compute.dxil
423ad94f8e06b4eee324d9db94a08d16431fdcba9526793d9b079eb4911c23db  a1b20bc47e3c9597.compute.dxil
60a0ae625445f43508fc832a5c00c06c16f7d4dc029f5a442962a9ff39aa54ae  a1b20bc47e3c9597.compute.views
001b9aacc618d05ae19c8f6e1d368abffcb10330667eb7b58b28ee0451f7e60e  a1bf269d5b19f025.compute.dxil
3a721832190f9f99bfd4cbfbcfbcbfe888d587a09e458586c7b3a2af618322d0  a25ed0e3d4d521ba.compute.dxil
d23b761813473f9ba9610576ec920486520cedeea95cc3fad1276a5126ac64a4  a41f0b553a07e79d.compute.dxil
1ef7a318a7708b89dacd840f5daefd0b86b8079c3025b8ac75e6325ca52025db  a41f0b553a07e79d.compute.views
5979141e94fc7ab9e16e48fad8e8032e7b0d46e304581de09c9155a1490eea87  a74a0746279f960d.compute.dxil
36d34a66e2a89bb7e188a36582918c12d393a00448f8aa86ef84fe0153457b9e  a74a0746279f960d.compute.views
bcfa3ea9a1d49d26969d80eaef484ca29f2d253216d35b1b8bc33527ca48f94d  a96bb7e19625fc8d.compute.dxil
953d7d99daf34c87389230aff6d16bb19965c5714440f69f70d828fe566f4b9c  a96bb7e19625fc8d.compute.views
be28a4cdd5c1495ae76595a851d0bb429ef4e080ba71f23a1adfc67d929e67ea  aeb93e0888250bd3.compute.dxil
36d34a66e2a89bb7e188a36582918c12d393a00448f8aa86ef84fe0153457b9e  aeb93e0888250bd3.compute.views
363442c9067d9550c14c62160d2b39f2a7dcab4d06c32b86f0616630a81b6b54  afeea48bbb9913ad.compute.dxil
1d8b63b9c006caec74bd5a99d07b43d3afa4855beeaf0887e136664b25fd22a7  afeea48bbb9913ad.compute.views
576444a3701acf929cc5a1cbd14224857814e801b1627f521296568aefd7df4f  b0f711280e298008.compute.dxil
cf1cfaa12817a72745b6da9133ce4c9983caee0b6b2287b8aa0ac7ced54411dc  b0f711280e298008.compute.views
e92f2699d736fa163b6fb3de54d146891328f9d19487580d6847ec3dd7b7f5fb  b1317a69b11072be.compute.dxil
5bb826c074b453d35910d74d4aafd75fc59a0b5c71800d8cfc9126618e0e28d4  b1e1f8b58b12a8bb.compute.dxil
59f7c3690e7f50a83e608c39038f4410b8fba6a11ae1dc55f973a86b1d4f22c9  b1e1f8b58b12a8bb.compute.views
70695c56e627e806ab46b95157bf6412a6b80eee24fcdbf0d4f26e02c0b0b478  b1eb5db361c10621.compute.dxil
3da9fa4454ebb5b7aa7eef31aed918303c782354ec586926ae173e82b0cdd252  b58eb3ca6ee46427.compute.dxil
a68d650b56dc0c9e07602d5956bf2a01d938e40254231dc3771727634b3d08e0  b58eb3ca6ee46427.compute.views
f4620123c4f468552e32b63624638d7c5deef88e6936a35c8e5ff7ea04c66ba2  b8f3f7979d6bbc50.compute.dxil
e8bf4b7e93232fbadb69c77da9cc6338d88267ff0cb31f181acc08a85e13d661  b96880482a17f632.compute.dxil
3bb97248df0edcedba8b966308399e2bab58e97387f4de78e318706d994d9876  be1e7049f0bd75d0.compute.dxil
220e6d1292fb91d352972a030aaab3fe1aa947aecf88a556de88013bb402695d  be1e7049f0bd75d0.compute.views
a43737c39fa1e1037811ab206a98be13ddc0c889676d262b6fcf11cb80b53bac  be59cd593738e557.compute.dxil
aabaf83916b7ba0df5302f9275d0a4ae4f0c11de99ce6a3dd3c24cdb7f6da018  be59cd593738e557.compute.views
7d04955b057cc664739326cd5165d8fa38b07ec15094493d7d4c74127e9c3d78  c07823591d4c66c0.compute.dxil
5f3e6e220e2432684a129a964ea622bc0d5981592d29d47f3803522b013704e9  c2d3fdeffa839418.compute.dxil
bc9cba98501220aab033617aa1a82d34df6e7c3ce62891c2a106b956b5d9df4d  c2d3fdeffa839418.compute.views
7b1258dfb52b16be3bfc51e392abb78b31bb80f34d54899ad2004e60cd6d1c61  c3f65a5eb6b8cbb3.pixel.dxil
7627e18331c5f2a3fa56806d71532a79715008a7fb1d05046127c650c3faa93a  c4183d3cbee28e8e.compute.dxil
3bb97248df0edcedba8b966308399e2bab58e97387f4de78e318706d994d9876  c44697c4f620d86e.compute.dxil
220e6d1292fb91d352972a030aaab3fe1aa947aecf88a556de88013bb402695d  c44697c4f620d86e.compute.views
9e19bf3ac1305237d05c46af251ba5d1a3649b7bcacdd0e982f09fa235e0c374  ca91c1392fd098a4.compute.dxil
0d558d0d5b03276d37ebd62d074564f12b80b01acd57715ddf09d2fe5338f30e  ca91c1392fd098a4.compute.views
31386f3cc2a31a17baf630e96b6b0e03f21d513bb14a3cbfab683cd4fcbfeb65  caf96a3229145fa6.compute.dxil
157563441e3f0547aeafd7fcfd46d77bf24ecff93b8ea67d0564b701447a2f20  caf96a3229145fa6.compute.views
03b66ffe0099d162b1351c671b4e34983e3c59b663948644e25d203c8248bf22  d3c330847c597f3c.compute.dxil
794509728e2b0dbf8cb6371c732687009ea619535c77770e561224e4dbb66dac  d50c03da6d935d87.compute.dxil
7ef577d66712aa1179396624ad5dc4103d117ee22e2a63710f37737e358b7f80  d50c03da6d935d87.compute.views
9e19bf3ac1305237d05c46af251ba5d1a3649b7bcacdd0e982f09fa235e0c374  d5f6125b52723fc9.compute.dxil
15ce69f9b71202d83b3048b7bf6308ec8a2c4098858804a56935cf54859769bd  d5f6125b52723fc9.compute.views
fe2c46f27127cec1eff8463742718da51ad626e16eb1ccc826519afb058600b9  d72397c79be4bd1a.compute.dxil
beb53b65a7d9623a4965a84e00e48d8d37ec826c36516c2328566e4529c66567  dbdbf36298727135.compute.dxil
9b8f516fc98e901b055893712d5806bb4ab8550315e24a0f9098a0d2d1d12dc5  dbdbf36298727135.compute.interface
ec1d216bf4128d1c3d74126bf2194cdcfc591cb677ce8b28e6051b5af8a4f8c4  dbdbf36298727135.compute.views
606c94d294da05d036a55ba5bcd129d4a6104402ae2df96a152920a2daee5848  e4a9f58e3acfcf7b.compute.dxil
7f318032e5f6a62eb156563074d8ed66bcf99a68d4fed2962250dae683037124  e4a9f58e3acfcf7b.compute.interface
36ca9bfe4d085fab0f7d84a46d26a71b55ab7bf8690ec566b00dd2303001e3e7  e8c962358d862e3f.compute.dxil
f0813cdae4d06a4f837e9302ca1738f4205843138f75688ca9f74b510d03ffe2  e8c962358d862e3f.compute.views
676fb60b43d66f790eb84ec8f9071a8f4a95e2ef3c848e03700c9b98a08c852f  e9c39e7efe3c508d.compute.dxil
0dc50cd9ebd53cbf1627df3f7c4b3ae62f90e3dda065b1fcf6a8b41129787bd3  e9c39e7efe3c508d.compute.views
83b71900bd6caba428cf7c96ade5864c88925175e3330e922894830262433c84  eae3498e6553afa8.compute.dxil
78ef54efc38d4a253f0ec17da8627805eeb972847e136922d9973c320c6af243  ecbdc68c0c21db6f.compute.dxil
ea97f235f62c45c0e6a9ff8f7d77b4ecafce891c9738b44e35cc0bd3ae95a008  f0c91b4d2578f5bf.compute.cbvs
179f5c3fa51e05803218483d3b916c484fdbe414379fa943b750daedf0b522a9  f0c91b4d2578f5bf.compute.dxil
96e9a094a8b6502b3fb389b4111a873eb9cac8d2c67b4ee31ba6169aa9ad7d03  f0c91b4d2578f5bf.compute.srvs
25c26b541adf19c3eb0d890fea6ea1468dcd9dcfd05ae94db208d44670c3ab00  f0c91b4d2578f5bf.compute.tsrvs
f17cb8e57c176cce1bea2ec88f95bd281ed8ef18a5480f1c4db6fb2c86e98b3d  f0c91b4d2578f5bf.compute.tuavs
8b181b60a2abe6187cc373c55df2490d96435762e8ff2b2a51dad52205112874  f22a76fcb967ee59.compute.dxil
b7684cbc57897c4dffa4fa9a78878ab217da8b1f41a36294adc7383915543d7b  f22a76fcb967ee59.compute.views
ea0ff0e38f08285aefa2b91d22e12c7a13bc4bb1e468f4181fda1ce16c34fb82  f607780aa8e502d0.compute.dxil
c7c66b35da4ad9482a3305119455e7685d0898106e492358a4663dd1267f721a  f607780aa8e502d0.compute.views
10ba6632fa707e871b7104a4f1b0a1fb64b088a5cabb3d91d4765cd4e61915ad  f656e96a62bb116b.compute.dxil
ac53950bf1fa8f2f7808de8923e794b0f57d9afee22e78c75c59e91b81a1877b  f656e96a62bb116b.compute.views
7a37c7b4b7a782b36e3f111bdf83027ea9c77118e13550c57ff39888b9d69d58  f76abe011ea678b3.compute.dxil
3b1b5dba8ec8e207e232ce3952a748acda5c7d0e7e38d4145772cddc14749fbc  f76abe011ea678b3.compute.views
2eea7e7b33fa26dbe104c6519a1c80d7e1e2bc442fc0ccb6e71eb94c459f47b7  fb515ca95d694c18.compute.dxil
bd80b02ebb430507d2e48411f2ffac5aadf8275dbed9c41a9017690730448902  fb515ca95d694c18.compute.views
9babdd7bf667170633e046dd1a00738adff6e6bf9d1236eaa0bceb71a58c4708  ffd9788ba9fec033.compute.dxil
b062bcbae0784633e844c091168ccc1a0abd39a49ced1e243ce3b8761eae179e  ffd9788ba9fec033.compute.views
c98cebb1d6651daecec48527fbd403d943d688c05a6aaba6a8d2b67c906e1db2  nvidia-od/191ecaed66eea3b1.compute.dxil";
