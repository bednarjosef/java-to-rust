package library.java.nio.file;

import java.nio.file.Files;
import java.nio.file.Path;
import library.java.net.URI;

/** Methods of {@code java.nio.file.Path}. */
public final class PathMethods {
    private PathMethods() {}

    public static URI toUri(Path path) {
        return URI.file("file://", path.toAbsolutePath().toString(), Files.isDirectory(path));
    }

    public static FileSystem getFileSystem(Path path) {
        return FileSystem.USUAL;
    }

    public static Path of(URI uri) {
        return Path.of(uri.path());
    }
}
