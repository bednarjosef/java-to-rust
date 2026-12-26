package library.java.nio.file;

import java.io.IOException;
import library.java.nio.file.attribute.BasicFileAttributes;

/** What is told of each file and directory of a walk. */
public interface FileVisitor<T> {
    FileVisitResult preVisitDirectory(T directory, BasicFileAttributes attributes) throws IOException;

    FileVisitResult visitFile(T file, BasicFileAttributes attributes) throws IOException;

    FileVisitResult visitFileFailed(T file, IOException failure) throws IOException;

    FileVisitResult postVisitDirectory(T directory, IOException failure) throws IOException;
}
