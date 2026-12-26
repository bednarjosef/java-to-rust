package library.java.io;

import java.io.File;
import library.java.net.URI;

/** Methods of {@code java.io.File}. */
public final class FileMethods {
    private FileMethods() {}

    public static URI toURI(File file) {
        return URI.file("file:", file.getAbsolutePath(), file.isDirectory());
    }
}
