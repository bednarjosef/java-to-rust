import java.io.File;
import java.io.IOException;
import java.nio.file.FileSystem;
import java.nio.file.FileSystems;
import java.nio.file.FileVisitResult;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.SimpleFileVisitor;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.stream.Collectors;
import java.util.stream.Stream;

/** Makes a small tree of files, goes through it in each way there is, and takes it away again. */
public class WalksOfTrees {
    /** The sizes of all files, by the way to them, but for what is in one directory. */
    static class Sizes extends SimpleFileVisitor<Path> {
        final Path root;
        final String without;
        final Map<String, Long> sizes = new TreeMap<>();
        int left;

        Sizes(Path root, String without) {
            this.root = root;
            this.without = without;
        }

        @Override
        public FileVisitResult preVisitDirectory(Path dir, BasicFileAttributes attrs) {
            return dir.getFileName().toString().equals(without) ? FileVisitResult.SKIP_SUBTREE : FileVisitResult.CONTINUE;
        }

        @Override
        public FileVisitResult visitFile(Path file, BasicFileAttributes attrs) {
            sizes.put(root.relativize(file).toString(), attrs.size());
            return FileVisitResult.CONTINUE;
        }

        @Override
        public FileVisitResult postVisitDirectory(Path dir, IOException e) {
            left++;
            return FileVisitResult.CONTINUE;
        }
    }

    static void remove(Path at) throws IOException {
        Files.walkFileTree(at, new SimpleFileVisitor<>() {
            @Override
            public FileVisitResult visitFile(Path file, BasicFileAttributes attrs) throws IOException {
                Files.delete(file);
                return FileVisitResult.CONTINUE;
            }

            @Override
            public FileVisitResult postVisitDirectory(Path dir, IOException e) throws IOException {
                Files.delete(dir);
                return FileVisitResult.CONTINUE;
            }
        });
    }

    static List<String> names(Path path) {
        List<String> all = new ArrayList<>();
        for (Path name : path) {
            all.add(name.toString());
        }
        return all;
    }

    public static void main(String[] args) throws IOException {
        Path dir = Files.createTempDirectory("walks");
        Files.createDirectories(dir.resolve("src/main"));
        Files.createDirectories(dir.resolve("out/old"));
        Files.writeString(dir.resolve("src/main/One.txt"), "one");
        Files.writeString(dir.resolve("src/Two.txt"), "two two");
        Files.writeString(dir.resolve("out/old/Three.txt"), "three");

        try (Stream<Path> all = Files.walk(dir)) {
            System.out.println(all.filter(Files::isRegularFile).map(p -> dir.relativize(p).toString()).sorted().collect(Collectors.toList()));
        }
        try (Stream<Path> near = Files.walk(dir, 1)) {
            System.out.println(near.count());
        }
        Sizes sizes = new Sizes(dir, "out");
        Files.walkFileTree(dir, sizes);
        System.out.println(sizes.sizes + " " + sizes.left);

        Path two = dir.resolve("src/Two.txt");
        BasicFileAttributes of = Files.readAttributes(two, BasicFileAttributes.class);
        System.out.println(of.size() + " " + of.isRegularFile() + " " + of.isDirectory() + " " + (of.lastModifiedTime().toMillis() > 1_000_000_000_000L)
                + " " + (Files.getLastModifiedTime(two).compareTo(of.lastModifiedTime()) == 0));
        System.out.println(Files.exists(two, LinkOption.NOFOLLOW_LINKS) + " " + Files.isDirectory(two, LinkOption.NOFOLLOW_LINKS));

        Path way = Path.of("a/./b/../c//d");
        System.out.println(way.normalize() + " " + Path.of("../x/../../y").normalize() + " " + Path.of("/../z").normalize());
        System.out.println(Path.of("a/b/c").relativize(Path.of("a/d")) + " " + Path.of("/x").relativize(Path.of("/x/y/z")));
        Path whole = Path.of("/usr/lib/jvm/release");
        System.out.println(whole.getNameCount() + " " + whole.getName(1) + " " + whole.subpath(1, 3) + " " + whole.getRoot() + " "
                + (Path.of("usr").getRoot() == null) + " " + names(whole));
        System.out.println(whole.toString().replace(whole.getFileSystem().getSeparator(), File.pathSeparator) + " "
                + FileSystems.getDefault().getPath("a", "b", "c"));
        FileSystem usual = FileSystems.getDefault();
        for (Path root : usual.getRootDirectories()) {
            System.out.println(root + " " + (whole.getFileSystem() == usual) + " " + usual.provider().getScheme());
        }
        remove(dir);
        System.out.println(Files.exists(dir));
    }
}
