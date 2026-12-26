package app;

import com.samskivert.mustache.Mustache;
import com.samskivert.mustache.MustacheException;
import com.samskivert.mustache.Template;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** Fills templates in from maps, lists and functions. */
public class Main {
    private static Map<String, Object> item(String name, double price, boolean sold) {
        Map<String, Object> out = new LinkedHashMap<>();
        out.put("name", name);
        out.put("price", price);
        out.put("sold", sold);
        return out;
    }

    public static void main(String[] args) {
        Map<String, Object> page = new LinkedHashMap<>();
        page.put("title", "Books & more");
        page.put("items", List.of(item("Emma", 7.5, false), item("Ulysses", 12.25, true), item("<None>", 0, false)));
        page.put("empty", List.of());
        page.put("owner", Map.of("name", "Ann", "city", Map.of("name", "Brno")));
        page.put("loud", (Mustache.Lambda) (frag, out) -> out.write(frag.execute().toUpperCase()));
        Template list = Mustache.compiler().compile(
            "# {{title}} {{{title}}}\n{{#items}}\n{{-index}}. {{name}} for {{price}}{{#sold}} (sold){{/sold}}{{^-last}},{{/-last}}\n{{/items}}\n"
                + "{{^empty}}nothing here{{/empty}}{{! a comment }}\n{{owner.city.name}} {{#owner}}{{name}} of {{city.name}}{{/owner}}\n{{#loud}}by {{owner.name}}{{/loud}}\n");
        System.out.print(list.execute(page));
        System.out.println(Mustache.compiler().escapeHTML(false).defaultValue("?").compile("{{title}} {{missing}}").execute(page));
        System.out.println(Mustache.compiler().withDelims("<% %>").compile("<%title%> {{title}}").execute(page));
        System.out.println(Mustache.compiler().withLoader(name -> new java.io.StringReader("[" + name + " {{title}}]")).compile("a {{>part}} b").execute(page));
        for (String broken : List.of("{{#a}} never closed", "{{missing}}", "{{/a}}")) {
            try {
                System.out.println(Mustache.compiler().compile(broken).execute(page));
            } catch (MustacheException e) {
                System.out.println("! " + e.getMessage());
            }
        }
    }
}
