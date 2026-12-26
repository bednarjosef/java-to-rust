import java.nio.file.*;
import java.util.*;
import java.util.stream.*;
public class PathsLent {
    public static void main(String[] a) {
        Path dir = Path.of("a/b");
        List<Path> all = List.of(Path.of("x"), Path.of("y/z"));
        System.out.println(all.stream().map(p -> dir.resolve(p).toString()).sorted().collect(Collectors.toList()));
        System.out.println(all.stream().map(p -> dir.resolve(p).getFileName().toString()).collect(Collectors.joining(",")));
    }
}
