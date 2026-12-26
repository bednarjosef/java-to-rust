package library.java.nio.file;

import java.io.IOException;
import library.java.nio.file.attribute.BasicFileAttributes;

/** One that goes everywhere, and passes failures on. */
public class SimpleFileVisitor<T> implements FileVisitor<T> {
    protected SimpleFileVisitor() {}

    @Override
    public FileVisitResult preVisitDirectory(T directory, BasicFileAttributes attributes) throws IOException {
        return FileVisitResult.CONTINUE;
    }

    @Override
    public FileVisitResult visitFile(T file, BasicFileAttributes attributes) throws IOException {
        return FileVisitResult.CONTINUE;
    }

    @Override
    public FileVisitResult visitFileFailed(T file, IOException failure) throws IOException {
        throw failure;
    }

    @Override
    public FileVisitResult postVisitDirectory(T directory, IOException failure) throws IOException {
        if (failure != null) {
            throw failure;
        }
        return FileVisitResult.CONTINUE;
    }
}
