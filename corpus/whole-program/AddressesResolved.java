import java.net.MalformedURLException;
import java.net.URL;
import java.util.ArrayList;
import java.util.List;

/** Links of a page made whole by the address of the page. */
public class AddressesResolved {
    static class Page {
        private final String address;
        private final List<String> links = new ArrayList<>();

        Page(String address) {
            this.address = address;
        }

        Page link(String to) {
            links.add(to);
            return this;
        }

        static URL whole(URL from, String to) throws MalformedURLException {
            URL url = new URL(from, to);
            if (url.getProtocol().startsWith("http") && url.getHost().isEmpty()) {
                throw new MalformedURLException("no host: " + url);
            }
            return url;
        }

        void print() {
            System.out.println(address);
            for (String link : links) {
                try {
                    URL url = whole(new URL(address), link);
                    System.out.println("  " + link + " -> " + url.toExternalForm() + " (" + url.getPath()
                            + (url.getQuery() == null ? "" : ", asks " + url.getQuery())
                            + (url.getRef() == null ? "" : ", at " + url.getRef())
                            + (url.getPort() == -1 ? "" : ", port " + url.getPort()) + ")");
                } catch (MalformedURLException e) {
                    System.out.println("  " + link + " is none: " + e.getMessage());
                }
            }
        }
    }

    public static void main(String[] args) throws MalformedURLException {
        new Page("https://example.com/shop/list.html?page=2").link("cart").link("/help#top").link("?page=3").link("../about/./us")
                .link("//cdn.example.com:8080/a.js").link("HTTP://Other.org").link("tel:123").link("#end").link("").print();
        new Page("http://user@host").link("one/two").link("http:").link("..").print();
        new Page("nowhere").link("x").print();
        URL one = new URL("http", "host", 80, "/a/b?c#d");
        URL two = new URL("http://HOST/a/b?c#d");
        System.out.println(one + " " + one.getFile() + " " + one.getAuthority() + " " + one.sameFile(two));
        System.out.println(two.getDefaultPort() + " " + new URL("ftp", "files", "x/y").toString());
    }
}
