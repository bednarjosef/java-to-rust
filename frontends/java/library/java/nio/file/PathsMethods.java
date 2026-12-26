package library.java.nio.file;

import java.nio.file.Path;
import library.java.net.URI;

/** Methods of {@code java.nio.file.Paths}. */
public final class PathsMethods {
    private PathsMethods() {}

    public static Path get(URI uri) {
        return Path.of(uri.path());
    }
}
