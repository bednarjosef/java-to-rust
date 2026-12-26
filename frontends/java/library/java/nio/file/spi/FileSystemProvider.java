package library.java.nio.file.spi;

/** What the files of the machine are found by. */
public final class FileSystemProvider {
    public static final FileSystemProvider USUAL = new FileSystemProvider();

    private FileSystemProvider() {}

    public String getScheme() {
        return "file";
    }
}
