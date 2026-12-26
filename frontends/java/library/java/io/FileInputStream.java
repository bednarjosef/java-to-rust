package library.java.io;

import java.io.File;
import java.io.IOException;
import java.nio.file.Files;

/** Reads the bytes of a file, which it takes all at once. */
public class FileInputStream extends InputStream {
    private final byte[] bytes;
    private int at;

    public FileInputStream(File file) throws IOException {
        this.bytes = Files.readAllBytes(file.toPath());
    }

    public FileInputStream(String name) throws IOException {
        this(new File(name));
    }

    @Override
    public int read() {
        return at < bytes.length ? bytes[at++] & 0xff : -1;
    }

    @Override
    public int available() {
        return bytes.length - at;
    }

    @Override
    public void close() {}
}
