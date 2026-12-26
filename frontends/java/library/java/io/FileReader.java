package library.java.io;

import java.io.File;
import java.io.IOException;

/** Reads the characters of a file. */
public class FileReader extends InputStreamReader {
    public FileReader(File file) throws IOException {
        super(new FileInputStream(file));
    }

    public FileReader(String name) throws IOException {
        super(new FileInputStream(name));
    }
}
