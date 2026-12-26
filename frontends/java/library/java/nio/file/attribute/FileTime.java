package library.java.nio.file.attribute;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.NoSuchFileException;
import java.nio.file.Path;

/** When a file was changed, in milliseconds. */
public final class FileTime implements Comparable<FileTime> {
    private final long millis;

    private FileTime(long millis) {
        this.millis = millis;
    }

    public static FileTime fromMillis(long millis) {
        return new FileTime(millis);
    }

    public static FileTime of(Path path) throws IOException {
        if (!Files.exists(path)) {
            throw new NoSuchFileException(path.toString());
        }
        return new FileTime(path.toFile().lastModified());
    }

    public long toMillis() {
        return millis;
    }

    @Override
    public int compareTo(FileTime other) {
        return Long.compare(millis, other.millis);
    }

    @Override
    public boolean equals(Object other) {
        return other instanceof FileTime time && time.millis == millis;
    }

    @Override
    public int hashCode() {
        return Long.hashCode(millis);
    }
}
