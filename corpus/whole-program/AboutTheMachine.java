import java.io.File;
import java.nio.file.Files;
import java.nio.file.Path;

/** What a program asks about where it runs. */
public class AboutTheMachine {
    private static final boolean WINDOWS = System.getProperty("os.name").toLowerCase().contains("win");
    private static final boolean MAC = System.getProperty("os.name", "").contains("OS X");

    static String kind() {
        return WINDOWS ? "windows" : MAC ? "mac" : "other";
    }

    static Path scratch(String name) {
        return Path.of(System.getProperty("java.io.tmpdir"), name);
    }

    public static void main(String[] args) {
        System.out.println(kind().equals(File.separator.equals("\\") ? "windows" : MAC ? "mac" : "other"));
        System.out.println(scratch("a.txt").getFileName() + " " + Files.isDirectory(scratch("a.txt").getParent()));
        System.out.println(Files.isDirectory(Path.of(System.getProperty("user.dir"))));
        System.out.println(System.getProperty("java.ext.dirs") + " " + System.getProperty("java.endorsed.dirs", "none"));
        System.out.println(System.getProperty("user.home").isEmpty() + " " + System.getProperty("about.color", "plain"));
    }
}
