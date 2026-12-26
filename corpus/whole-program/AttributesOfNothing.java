import java.util.*;

/** A copy of a map that is always empty, with a type of its own. */
public class AttributesOfNothing {
    static class Context {
        Map<String, String> extended(String tag, Map<String, String> defaults) {
            Map<String, String> attributes = new LinkedHashMap<>(defaults);
            return attributes;
        }
    }

    static class Renderer {
        private final Context context;
        private final StringBuilder html = new StringBuilder();

        Renderer(Context context) {
            this.context = context;
        }

        private Map<String, String> attributes(String tag) {
            return attributes(tag, Map.of());
        }

        private Map<String, String> attributes(String tag, Map<String, String> defaults) {
            return context.extended(tag, defaults);
        }

        void tag(String name, Map<String, String> attributes) {
            html.append('<').append(name);
            for (Map.Entry<String, String> entry : attributes.entrySet()) {
                html.append(' ').append(entry.getKey());
                if (entry.getValue() != null) html.append("=\"").append(entry.getValue()).append('"');
            }
            html.append('>');
        }

        void link(String to) {
            Map<String, String> attributes = new LinkedHashMap<>();
            attributes.put("href", to.toLowerCase());
            attributes.put("hidden", null);
            tag("a", attributes);
        }
    }

    public static void main(String[] args) {
        Renderer r = new Renderer(new Context());
        r.tag("p", r.attributes("p"));
        r.tag("li", r.attributes("li"));
        r.link("X.html");
        System.out.println(r.html);
    }
}
