use bpaf::Bpaf;

#[derive(Debug, Clone, Bpaf)]
#[bpaf(adjacent)]
pub struct RestOptions {
    rest: (),

    /// Generate the files with a specific namespace.
    #[bpaf(long("namespace"), argument("A/B/C"))]
    pub namespace: Option<String>,
}
