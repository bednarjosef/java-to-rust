package app;

import org.commonmark.node.AbstractVisitor;
import org.commonmark.node.Heading;
import org.commonmark.node.Link;
import org.commonmark.node.Node;
import org.commonmark.node.Text;
import org.commonmark.parser.Parser;
import org.commonmark.renderer.html.HtmlRenderer;
import org.commonmark.renderer.markdown.MarkdownRenderer;
import org.commonmark.renderer.text.TextContentRenderer;

/** Markdown to HTML, to text, and back. */
public class Main {
    private static final String TEXT = "# Title with *stress*\n\nA paragraph with **strong words**, `code`, a [link](https://example.com \"To it\")\n"
        + "and an ![image](a.png). Line\\\nbreak.\n\n* one\n* two\n    1. inner\n    2. more\n\n* three\n\n> A quote\n> goes on\n\n```java\nint x = 1 < 2 ? 3 : 4;\n```\n\n"
        + "Setext\n------\n\n    indented code\n\n<div>raw</div>\n\n***\n\n[ref] and <http://auto.link> &amp; &copy; \\*not stress\\*\n\n[ref]: /url 'Titled'\n";

    static class Counter extends AbstractVisitor {
        int words;
        StringBuilder outline = new StringBuilder();

        @Override
        public void visit(Text text) {
            words += text.getLiteral().split("\\W+").length;
            visitChildren(text);
        }

        @Override
        public void visit(Heading heading) {
            outline.append(heading.getLevel()).append(' ');
            visitChildren(heading);
        }

        @Override
        public void visit(Link link) {
            outline.append(link.getDestination()).append(' ');
            visitChildren(link);
        }
    }

    public static void main(String[] args) {
        Parser parser = Parser.builder().build();
        Node document = parser.parse(TEXT);
        System.out.println(HtmlRenderer.builder().build().render(document));
        System.out.println(HtmlRenderer.builder().escapeHtml(true).softbreak("<br/>").build().render(parser.parse("a\nb <i>c</i>")));
        System.out.println(TextContentRenderer.builder().build().render(document));
        System.out.println(MarkdownRenderer.builder().build().render(document));
        Counter counter = new Counter();
        document.accept(counter);
        System.out.println(counter.words + " " + counter.outline);
    }
}
