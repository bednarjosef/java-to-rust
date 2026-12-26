package library.java.io;

import java.io.IOException;

/** A file that a program brings with it. */
public final class Resource {
    private Resource() {}

    public static InputStream open(java.io.InputStream file) {
        try {
            return file == null ? null : new ByteArrayInputStream(file.readAllBytes());
        } catch (IOException e) {
            return null;
        }
    }
}
