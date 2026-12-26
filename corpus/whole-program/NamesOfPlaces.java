import java.io.File;
import java.net.MalformedURLException;
import java.net.URI;
import java.net.URISyntaxException;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/** Takes addresses apart, puts them together, and goes from one to another. */
public class NamesOfPlaces {
    static void parts(String text) {
        try {
            URI uri = new URI(text);
            System.out.println(uri + " = " + uri.getScheme() + " | " + uri.getSchemeSpecificPart() + " | " + uri.getAuthority() + " | "
                    + uri.getUserInfo() + " | " + uri.getHost() + " | " + uri.getPort() + " | " + uri.getPath() + " | " + uri.getQuery() + " | "
                    + uri.getFragment() + " | " + uri.isAbsolute() + " " + uri.isOpaque());
        } catch (URISyntaxException e) {
            System.out.println("no address: " + e.getInput() + " at " + e.getIndex());
        }
    }

    static String found(String name) {
        return switch (URI.create(name).getScheme()) {
            case "file" -> "a file";
            case "http", "https" -> "on the net";
            case null, default -> "somewhere";
        };
    }

    public static void main(String[] args) throws Exception {
        for (String text : List.of("http://ann@example.org:8080/a%20b/c?x=1&y=%C3%A9#top", "mailto:ann@example.org", "../up/./here", "file:/tmp/x",
                "urn:isbn:12345", "//host/only", "#end", "http://under_score/x", "a b", "x:", "string:///pack/Name.java")) {
            parts(text);
        }

        URI base = URI.create("http://example.org/docs/guide/index.html?old#there");
        for (String text : List.of("next.html", "../img/a.png", "/root", "#here", "?new", "https://other.org/x", "", "../../../far", "./")) {
            System.out.println(base.resolve(text));
        }
        System.out.println(URI.create("a/./b/../c/").normalize() + " " + URI.create("/../x//y").normalize() + " " + URI.create("./a:b").normalize()
                + " " + URI.create("x/..").normalize() + "|");
        URI root = URI.create("file:/work/src/");
        System.out.println(root.relativize(URI.create("file:/work/src/a/B.java")) + " " + root.relativize(URI.create("file:/work/out/C.java")));

        System.out.println(new URI("string", null, "/a b/ü.txt", null) + " " + new URI("http", "ann", "example.org", 80, "/p", "q=1 2", "f")
                + " " + new URI("jar", "file:x y", "z").toASCIIString() + " " + new URI("http", "h", "/é", "").toASCIIString());
        System.out.println(URI.create("HTTP://Example.ORG/a").equals(URI.create("http://example.org/a")) + " "
                + URI.create("http://example.org/a").equals(URI.create("http://example.org/A")));

        Map<URI, Integer> sizes = new TreeMap<>();
        sizes.put(URI.create("b:/2"), 2);
        sizes.put(URI.create("a:/1"), 1);
        System.out.println(sizes + " " + sizes.get(URI.create("A:/1")));

        Path path = Path.of("/no such place/a#b.txt");
        URI of = path.toUri();
        System.out.println(of + " " + Paths.get(of) + " " + Path.of(of).equals(path) + " " + new File("/no/File").toURI() + " " + of.toURL().getProtocol());
        System.out.println(found("file:/x") + ", " + found("https://x") + ", " + found("x"));
        try {
            URI.create("relative").toURL();
        } catch (IllegalArgumentException | MalformedURLException e) {
            System.out.println("not absolute");
        }
        try {
            URI.create("http://[broken");
        } catch (IllegalArgumentException e) {
            System.out.println("broken");
        }
    }
}
