import org.jsoup.Jsoup;
import org.jsoup.nodes.*;

public class Main {
    public static void main(String[] args) {
        String html = "<html><head><title>Shop &amp; more</title></head><body><div id=a class='x y'><p>One <b>two</b> three</p>"
            + "<ul><li>1<li class=y>2<li>3</ul></div><a href='/next?p=1&q=2'>next</a><table><tr><td>c</table></body></html>";
        Document document = Jsoup.parse(html, "https://example.com/");
        System.out.println(document.title());
        System.out.println(document.body().html());
        for (Element e : document.select("li, .y, a[href]")) {
            System.out.println(e.tagName() + " " + e.text() + " " + e.className() + " " + e.cssSelector());
        }
        System.out.println(document.select("a").first().absUrl("href"));
        document.select("p").first().append("<i>more</i>").attr("lang", "en");
        System.out.println(document.select("div > p").outerHtml());
        System.out.println(document.getElementById("a").children().size());
    }
}
