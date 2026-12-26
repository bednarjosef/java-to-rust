/// The way from one path to another: `../b` from `x/a` to `x/b`.
pub fn way_between(from: impl AsRef<Path>, to: impl AsRef<Path>) -> PathBuf {
    let (from, to) = (from.as_ref(), to.as_ref());
    assert_eq!(from.is_absolute(), to.is_absolute(), "one of the paths is absolute");
    let shared = from.components().zip(to.components()).take_while(|(a, b)| a == b).count();
    let up = from.components().skip(shared).map(|_| Component::ParentDir);
    up.chain(to.components().skip(shared)).collect()
}
