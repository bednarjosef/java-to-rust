package library.java.nio.file.attribute;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;

/** What is known of a file or a directory, as it was when that was asked for. */
public final class BasicFileAttributes {
    private final boolean directory;
    private final boolean file;
    private final boolean link;
    private final long size;
    private final FileTime changed;

    private BasicFileAttributes(Path path, boolean link) throws IOException {
        this.link = link;
        directory = !link && Files.isDirectory(path);
        file = !link && Files.isRegularFile(path);
        size = link ? 0 : Files.size(path);
        changed = FileTime.of(path);
    }

    /** Of what a link leads to if {@code follow}, and else of the link itself, of which only that is known. */
    public static BasicFileAttributes of(Path path, boolean follow) throws IOException {
        return new BasicFileAttributes(path, !follow && Files.isSymbolicLink(path));
    }

    public boolean isDirectory() {
        return directory;
    }

    public boolean isRegularFile() {
        return file;
    }

    public boolean isSymbolicLink() {
        return link;
    }

    public boolean isOther() {
        return !directory && !file && !link;
    }

    public long size() {
        if (link) {
            throw new UnsupportedOperationException("the size of a link");
        }
        return size;
    }

    public FileTime lastModifiedTime() {
        return changed;
    }
}
