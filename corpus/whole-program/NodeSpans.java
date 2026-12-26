import java.util.*;

public class NodeSpans {
    static class Node {
        Node next;
        String name;
        Node(String name) { this.name = name; }
        String shown() { return "<" + name + ">"; }
    }
    static class Text extends Node {
        String text;
        Text(String text) { super("text"); this.text = text; }
        @Override String shown() { return text; }
    }
    static class Between implements Iterable<Node> {
        final Node first, end;
        Between(Node first, Node end) { this.first = first; this.end = end; }
        @Override public Iterator<Node> iterator() {
            return new Iterator<Node>() {
                Node node = first;
                @Override public boolean hasNext() { return node != null && node != end; }
                @Override public Node next() { Node n = node; node = node.next; return n; }
            };
        }
    }
    static class Run {
        final List<Text> texts = new ArrayList<>();
        Iterable<Text> last(int n) { return texts.subList(texts.size() - n, texts.size()); }
    }
    static class Spans {
        final StringBuilder all = new StringBuilder();
        void addAll(Iterable<? extends Node> nodes) {
            for (Node n : nodes) {
                all.append(n.shown()).append(' ');
            }
        }
    }
    public static void main(String[] args) {
        Node a = new Node("a"), b = new Text("b"), c = new Node("c"), d = new Text("d");
        a.next = b; b.next = c; c.next = d;
        Run run = new Run();
        for (String s : List.of("x", "y", "z")) run.texts.add(new Text(s));
        Spans spans = new Spans();
        spans.addAll(new Between(a, d));
        spans.addAll(run.last(2));
        spans.addAll(List.of(d, a));
        System.out.println(spans.all);
    }
}
