package library.java.nio.file;

import java.io.File;
import java.nio.file.Path;
import java.util.List;
import library.java.nio.file.spi.FileSystemProvider;

/** The files of the machine. There are no others here, such as those in an archive. */
public final class FileSystem {
    static final FileSystem USUAL = new FileSystem();

    private FileSystem() {}

    public String getSeparator() {
        return File.separator;
    }

    public Path getPath(String first, String... more) {
        return Path.of(first, more);
    }

    public Iterable<Path> getRootDirectories() {
        return List.of(Path.of("/"));
    }

    public FileSystemProvider provider() {
        return FileSystemProvider.USUAL;
    }

    public boolean isOpen() {
        return true;
    }

    public boolean isReadOnly() {
        return false;
    }

    public void close() {
        throw new UnsupportedOperationException("closing the files of the machine");
    }
}
