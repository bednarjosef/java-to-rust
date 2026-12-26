import java.util.ArrayList;
import java.util.Collection;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Function;
import java.util.function.IntFunction;

/** Settings that say how lists, sets and maps are made: with room for so many, or with what there is. */
public class MakersWithRoom {
    static class Settings {
        IntFunction<List<String>> lists = ArrayList::new;
        IntFunction<Map<String, Integer>> maps = LinkedHashMap::new;
        Function<Collection<String>, Set<String>> sets = HashSet::new;
    }

    public static void main(String[] args) {
        Settings settings = new Settings();
        List<String> words = settings.lists.apply(4);
        Map<String, Integer> sizes = settings.maps.apply(8);
        for (String word : "one two three two one".split(" ")) {
            words.add(word);
            sizes.merge(word, word.length(), Integer::sum);
        }
        System.gc();
        System.out.println(words + " " + sizes + " " + settings.sets.apply(words).size());
    }
}
