import java.io.File;
import java.io.IOException;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.util.ArrayList;
import java.util.List;

/** Makes a small tree of files in a new directory, looks at it, and takes it away again. */
public class PlacesOfFiles {
    /** All files below, each with its size, in the order of their names. */
    static void listed(Path at, String before, List<String> out) throws IOException {
        List<Path> here = new ArrayList<>();
        try (DirectoryStream<Path> all = Files.newDirectoryStream(at)) {
            for (Path p : all) {
                here.add(p);
            }
        }
        here.sort(null);
        for (Path p : here) {
            String name = before + p.getFileName();
            if (Files.isDirectory(p)) {
                out.add(name + File.separator);
                listed(p, name + "/", out);
            } else {
                out.add(name + " " + Files.size(p));
            }
        }
    }

    static void remove(Path at) throws IOException {
        if (Files.isDirectory(at)) {
            try (DirectoryStream<Path> all = Files.newDirectoryStream(at)) {
                for (Path p : all) {
                    remove(p);
                }
            }
        }
        Files.delete(at);
    }

    public static void main(String[] args) throws IOException {
        Path dir = Files.createTempDirectory("places");
        Files.createDirectory(dir.resolve("notes"));
        Files.createDirectories(dir.resolve("a").resolve("b"));
        Path first = dir.resolve("notes").resolve("first.txt");
        Files.writeString(first, "one\n");
        Files.writeString(first, "two\n", StandardOpenOption.APPEND);
        Files.write(dir.resolve("a").resolve("raw"), new byte[] {1, 2, 3});
        List<String> all = new ArrayList<>();
        listed(dir, "", all);
        System.out.println(all);
        System.out.print(Files.readString(first));
        System.out.println(Files.isSameFile(first, dir.resolve("a/../notes/first.txt")) + " " + Files.isSymbolicLink(first)
                + " " + Files.notExists(first) + " " + Files.deleteIfExists(dir.resolve("none")));
        File file = first.toFile();
        System.out.println(file.getName() + " " + file.length() + " " + file.isAbsolute() + " " + new File("x", "y.txt").getPath()
                + " " + new File(file.getParentFile(), "none").length());
        System.out.println(dir.toRealPath().equals(dir.resolve("a").resolve("..").toRealPath()));
        try {
            System.out.println(Files.size(dir.resolve("none")));
        } catch (IOException e) {
            System.out.println("no such file");
        }
        remove(dir);
        System.out.println(Files.exists(dir));
    }
}
