use vw_docs_core::creator_docs::*;
#[test]
#[ignore = "provide VW_ARCHIVE and VW_COMMIT to check a saved archive"]
fn real_archive() -> anyhow::Result<()> {
    let docs = parse_archive(
        &std::fs::read(std::env::var("VW_ARCHIVE")?)?,
        &std::env::var("VW_COMMIT")?,
        || false,
    )?;
    let counts = docs.compute_counts();
    println!(
        "{counts:?} guides={} pages with examples={} members={}",
        docs.entities.iter().filter(|e| e.kind == "guide").count(),
        docs.entities
            .iter()
            .filter(|e| e.all_samples().next().is_some())
            .count(),
        docs.entities.iter().map(|e| e.members.len()).sum::<usize>()
    );
    assert!(counts.entities > 1500);
    Ok(())
}
