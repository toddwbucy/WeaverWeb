//! **The suite's log captures** are `weaver_link::test_log`'s. The guard that
//! every test of the three packages takes them stands here.

pub(crate) use weaver_link::test_log::*;

#[cfg(test)]
mod tests {
    /// **A test scopes a subscriber or sets the process's only through this
    /// module**, so no test's capture misses a line for another's order.
    ///
    /// Perturbation: set a subscriber with `tracing::subscriber` directly
    /// in any test file, and this names it.
    #[test]
    fn a_subscriber_is_set_only_through_this_module() {
        let calls = ["set_default(", "set_global_default(", "with_default("];
        let found: Vec<String> = crate::test_dir::rust_sources()
            .into_iter()
            .filter(|(path, _)| !path.ends_with("src/test_log.rs"))
            .flat_map(|(path, text)| {
                text.lines()
                    .enumerate()
                    .filter(|(_, line)| calls.iter().any(|call| line.contains(call)))
                    .map(|(at, _)| format!("{}:{}", path.display(), at + 1))
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(
            found.is_empty(),
            "set through `test_log::scoped`: {found:?}"
        );
    }
}
