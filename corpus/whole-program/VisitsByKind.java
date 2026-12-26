import java.util.ArrayList;
import java.util.List;

/** A visitor with a method of one name for each kind of node, and lists that are turned around. */
public class VisitsByKind {
    interface Visitor {
        void visit(Heading heading);

        void visit(Paragraph paragraph);

        void visit(Link link);

        void visit(Words words);
    }

    abstract static class Node {
        final List<Node> children = new ArrayList<>();

        Node with(Node... more) {
            for (Node node : more) {
                children.add(node);
            }
            return this;
        }

        abstract void accept(Visitor visitor);
    }

    static class Heading extends Node {
        final int level;

        Heading(int level) {
            this.level = level;
        }

        @Override
        void accept(Visitor visitor) {
            visitor.visit(this);
        }
    }

    static class Paragraph extends Node {
        @Override
        void accept(Visitor visitor) {
            visitor.visit(this);
        }
    }

    static class Link extends Node {
        final String target;

        Link(String target) {
            this.target = target;
        }

        @Override
        void accept(Visitor visitor) {
            visitor.visit(this);
        }
    }

    static class Words extends Node {
        final String text;

        Words(String text) {
            this.text = text;
        }

        @Override
        void accept(Visitor visitor) {
            visitor.visit(this);
        }
    }

    abstract static class Walker implements Visitor {
        void children(Node node) {
            for (Node child : node.children) {
                child.accept(this);
            }
        }

        @Override
        public void visit(Heading heading) {
            children(heading);
        }

        @Override
        public void visit(Paragraph paragraph) {
            children(paragraph);
        }

        @Override
        public void visit(Link link) {
            children(link);
        }

        @Override
        public void visit(Words words) {}
    }

    static class Html extends Walker {
        private final StringBuilder out = new StringBuilder();

        @Override
        public void visit(Heading heading) {
            out.append("<h").append(heading.level).append('>');
            children(heading);
            out.append("</h").append(heading.level).append('>');
        }

        @Override
        public void visit(Paragraph paragraph) {
            out.append("<p>");
            children(paragraph);
            out.append("</p>");
        }

        @Override
        public void visit(Link link) {
            out.append("<a href=\"").append(link.target).append("\">");
            children(link);
            out.append("</a>");
        }

        @Override
        public void visit(Words words) {
            out.append(words.text);
        }
    }

    static class Targets extends Walker {
        final List<String> found = new ArrayList<>();

        @Override
        public void visit(Link link) {
            found.add(link.target);
            children(link);
        }
    }

    static void turn(int[] cells) {
        for (int i = 0, j = cells.length - 1; i < j; i++, j--) {
            int held = cells[i];
            cells[i] = cells[j];
            cells[j] = held;
        }
    }

    public static void main(String[] args) {
        Node page = new Paragraph().with(new Heading(2).with(new Words("On trees")),
                new Words("See "), new Link("/oak").with(new Words("the oak")), new Words(" or "),
                new Link("/elm").with(new Words("the elm")));
        Html html = new Html();
        page.accept(html);
        System.out.println(html.out);
        Targets targets = new Targets();
        page.accept(targets);
        System.out.println(targets.found);
        int[] cells = {3, 1, 4, 1, 5, 9, 2};
        turn(cells);
        StringBuilder line = new StringBuilder();
        for (int cell : cells) {
            line.append(cell).append(' ');
        }
        System.out.println(line.toString().trim());
        int[] none = {};
        turn(none);
        System.out.println(none.length);
    }
}
