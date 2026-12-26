import java.util.*;

/** A tree that is written by parts which all have the one writer in common. */
public class OneWriter {
    static class Node {
        final List<Node> inside = new ArrayList<>();
        final String kind;
        final String text;

        Node(String kind, String text) {
            this.kind = kind;
            this.text = text;
        }

        Node with(Node n) {
            inside.add(n);
            return this;
        }
    }

    static class TextWriter {
        private final StringBuilder buffer;
        private final String step;
        private int depth;

        TextWriter(StringBuilder out, int width) {
            buffer = out;
            if (width > 4) {
                step = " ";
            } else {
                step = " ".repeat(width);
            }
        }

        void line(String s) {
            for (int i = 0; i < depth; i++) buffer.append(step);
            buffer.append(s).append('\n');
        }
    }

    interface Context {
        TextWriter writer();

        void render(Node node);
    }

    interface Part {
        Set<String> kinds();

        void render(Node node);
    }

    static class Plain implements Part {
        private final Context context;
        private final TextWriter writer;

        Plain(Context context) {
            this.context = context;
            this.writer = context.writer();
        }

        @Override
        public Set<String> kinds() { return Set.of("item", "list"); }

        @Override
        public void render(Node node) {
            writer.line(node.kind + " " + node.text);
            writer.depth++;
            for (Node n : node.inside) context.render(n);
            writer.depth--;
        }
    }

    static class Loud implements Part {
        private final Context context;

        Loud(Context context) { this.context = context; }

        @Override
        public Set<String> kinds() { return Set.of("title"); }

        @Override
        public void render(Node node) {
            context.writer().line(node.text.toUpperCase());
            for (Node n : node.inside) context.render(n);
        }
    }

    static class Renderer {
        private final int width;

        Renderer(int width) { this.width = width; }

        void render(Node node, StringBuilder output) {
            All all = new All(new TextWriter(output, width));
            all.render(node);
        }

        String render(Node node) {
            StringBuilder sb = new StringBuilder();
            render(node, sb);
            return sb.toString();
        }

        private static class All implements Context {
            private final TextWriter writer;
            private final Map<String, Part> parts = new HashMap<>();

            All(TextWriter writer) {
                this.writer = writer;
                for (Part p : List.of(new Plain(this), new Loud(this))) {
                    for (String kind : p.kinds()) parts.put(kind, p);
                }
            }

            @Override
            public TextWriter writer() { return writer; }

            @Override
            public void render(Node node) {
                Part p = parts.get(node.kind);
                if (p != null) p.render(node);
            }
        }
    }

    public static void main(String[] args) {
        Node all = new Node("title", "tools").with(new Node("list", "of wood").with(new Node("item", "mallet")).with(new Node("sketch", "none")))
                .with(new Node("item", "vice"));
        System.out.print(new Renderer(args.length + 2).render(all));
    }
}
