package library.java.nio.file;

/** Gives the files of the machine. */
public final class FileSystems {
    private FileSystems() {}

    public static FileSystem getDefault() {
        return FileSystem.USUAL;
    }
}
