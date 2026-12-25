package shop.report;

import static shop.model.Money.*;
import static shop.store.Store.Kind.PAPER;

import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;
import shop.model.Item;
import shop.store.Store;

public abstract class Report {
    private static int made;
    protected final Store store;

    protected Report(Store store) {
        this.store = store;
        made++;
    }

    protected abstract String title();

    protected abstract void body(StringBuilder out);

    public final String write() {
        StringBuilder out = new StringBuilder("== ").append(title()).append(" #").append(made).append('\n');
        body(out);
        return out.toString();
    }

    public static Report prices(Store store) {
        return new Report(store) {
            @Override
            protected String title() {
                return "prices";
            }

            @Override
            protected void body(StringBuilder out) {
                store.matching(i -> i.cents() > 0).stream()
                        .sorted(Comparator.comparingLong(Item::cents).reversed().thenComparing(Item::name))
                        .forEach(i -> out.append(i.label()).append('\n'));
                out.append("all ").append(show(total(12, 30L, 5))).append('\n');
            }
        };
    }

    public static Report kinds(Store from) {
        class Kinds extends Report {
            Kinds() {
                super(from);
            }

            @Override
            protected String title() {
                return "kinds";
            }

            @Override
            protected void body(StringBuilder out) {
                for (Map.Entry<Store.Kind, List<Item>> e : store.byKind().entrySet()) {
                    String names = e.getValue().stream().map(Item::name).collect(Collectors.joining(", "));
                    out.append(e.getKey() == PAPER ? "paper" : e.getKey().code()).append(": ").append(names).append('\n');
                }
            }
        }
        return new Kinds();
    }
}
