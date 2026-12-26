package library.java.nio.file;

import java.io.IOException;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import java.util.function.BiPredicate;
import java.util.stream.Stream;
import library.java.nio.file.attribute.BasicFileAttributes;
import library.java.nio.file.attribute.FileTime;

/** Methods of {@code java.nio.file.Files}: those that go through directories, or tell more of a file than its size. */
public final class FilesMethods {
    private FilesMethods() {}

    public static Stream<Path> walk(Path start, FileVisitOption... options) throws IOException {
        return walk(start, Integer.MAX_VALUE, options);
    }

    public static Stream<Path> walk(Path start, int depth, FileVisitOption... options) throws IOException {
        List<Path> all = new ArrayList<>();
        BasicFileAttributes.of(start, options.length > 0);
        add(start, depth, options.length > 0, all);
        return all.stream();
    }

    private static void add(Path at, int depth, boolean follow, List<Path> all) throws IOException {
        all.add(at);
        if (depth > 0 && Files.isDirectory(at) && (follow || !Files.isSymbolicLink(at))) {
            try (DirectoryStream<Path> entries = Files.newDirectoryStream(at)) {
                for (Path entry : entries) {
                    add(entry, depth - 1, follow, all);
                }
            }
        }
    }

    public static Stream<Path> find(Path start, int depth, BiPredicate<Path, BasicFileAttributes> wanted, FileVisitOption... options)
            throws IOException {
        List<Path> found = new ArrayList<>();
        for (Path path : walk(start, depth, options).toList()) {
            if (wanted.test(path, BasicFileAttributes.of(path, options.length > 0))) {
                found.add(path);
            }
        }
        return found.stream();
    }

    public static Path walkFileTree(Path start, FileVisitor<? super Path> visitor) throws IOException {
        visit(start, Integer.MAX_VALUE, false, visitor);
        return start;
    }

    public static Path walkFileTree(Path start, Set<FileVisitOption> options, int depth, FileVisitor<? super Path> visitor)
            throws IOException {
        visit(start, depth, options.contains(FileVisitOption.FOLLOW_LINKS), visitor);
        return start;
    }

    private static FileVisitResult visit(Path at, int depth, boolean follow, FileVisitor<? super Path> visitor) throws IOException {
        BasicFileAttributes attributes;
        try {
            attributes = BasicFileAttributes.of(at, follow);
        } catch (IOException e) {
            return visitor.visitFileFailed(at, e);
        }
        if (depth == 0 || !attributes.isDirectory()) {
            return visitor.visitFile(at, attributes);
        }
        List<Path> entries = new ArrayList<>();
        try (DirectoryStream<Path> all = Files.newDirectoryStream(at)) {
            for (Path entry : all) {
                entries.add(entry);
            }
        } catch (IOException e) {
            return visitor.visitFileFailed(at, e);
        }
        FileVisitResult before = visitor.preVisitDirectory(at, attributes);
        if (before != FileVisitResult.CONTINUE) {
            return before == FileVisitResult.SKIP_SUBTREE ? FileVisitResult.CONTINUE : before;
        }
        for (Path entry : entries) {
            FileVisitResult next = visit(entry, depth - 1, follow, visitor);
            if (next == FileVisitResult.TERMINATE) {
                return next;
            }
            if (next == FileVisitResult.SKIP_SIBLINGS) {
                break;
            }
        }
        return visitor.postVisitDirectory(at, null);
    }

    public static BasicFileAttributes readAttributes(Path path, Class<BasicFileAttributes> type, LinkOption... options) throws IOException {
        return BasicFileAttributes.of(path, options.length == 0);
    }

    public static FileTime getLastModifiedTime(Path path, LinkOption... options) throws IOException {
        return FileTime.of(path);
    }
}
