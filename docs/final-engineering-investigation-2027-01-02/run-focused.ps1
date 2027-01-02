# Run from the repository root. Uses a dedicated build cache.
$ErrorActionPreference = 'Continue'
$root = (Get-Location).Path
$evidence = Join-Path $root 'docs/final-engineering-investigation-2027-01-02'
$env:CARGO_BUILD_JOBS = '1'
$env:RUST_TEST_THREADS = '1'
$env:CARGO_TARGET_DIR = Join-Path $root 'qualification-final-tmp/focused-target'
$env:TEMP = Join-Path $root 'qualification-final-tmp/test-temp'
$env:TMP = $env:TEMP
New-Item -ItemType Directory -Force -Path $env:TEMP | Out-Null
$jobs = @(
    @('mds','rust/export/Cargo.toml','-p','octavius-mds','--lib'),
    @('audio','rust/export/Cargo.toml','-p','ner-audio','--test','audio_mixer_test','--test','rack_pipeline_test'),
    @('decoder','rust/export/Cargo.toml','-p','ner-decoder','--test','color_metadata_test'),
    @('transitions','rust/export/Cargo.toml','-p','integration-tests','--test','integration_test','--test','transition_between_ab_invariant','--test','transition_parity_18','--test','parity_test'),
    @('vcs','rust/engine/Cargo.toml','-p','octavius-vcs','--test','durability_item10_test','--test','durability_item11_test','--test','durability_item12_test','--test','durability_item13_test','--test','durability_item14_test','--test','durability_item15_test','--test','durability_item68_test','--test','durability_item9_test','--test','keyframe_adapter_test','--test','media_deletion_pipeline_test','--no-fail-fast'),
    @('transition-engine','rust/engine/Cargo.toml','-p','octavius-playback','--lib','transition_chain::tests::evaluation_order_effects_then_transition_per_runtime_authority')
)
foreach ($job in $jobs) {
    $label = $job[0]
    $manifest = $job[1]
    $arguments = @($job | Select-Object -Skip 2)
    cargo test --manifest-path $manifest --offline @arguments 2>&1 |
        Out-File -Encoding utf8 (Join-Path $evidence "focused-$label.log")
    "$label`t$LASTEXITCODE" | Add-Content (Join-Path $evidence 'focused-exits.tsv')
}
