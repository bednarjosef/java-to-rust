import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Random;
import java.util.Set;
import java.util.TreeMap;
import java.util.stream.Collectors;

/** Writes the log of a made-up web shop, reads it back line by line and reports on it. */
public class LogAnalyzer {
    private static final int DEFAULT_ROUNDS = 10;
    private static final int LINES_PER_ROUND = 30_000;

    public static void main(String[] args) {
        int rounds = args.length > 0 ? Integer.parseInt(args[0]) : DEFAULT_ROUNDS;
        LogWriter writer = new LogWriter(new Random(2024));
        Report report = new Report();
        for (int i = 0; i < rounds; i++) {
            for (String line : writer.write(LINES_PER_ROUND)) {
                report.add(LogEntry.parse(line));
            }
        }
        report.print();
    }
}

enum Level {
    DEBUG, INFO, WARN, ERROR
}

class LogWriter {
    private static final String[] USERS = {"ada", "grace", "linus", "ken", "dennis", "barbara", "edsger", "donald"};
    private static final String[] PAGES = {"/", "/cart", "/search", "/product", "/checkout", "/login", "/help"};
    private static final String[] PROBLEMS = {"timeout while reading", "connection refused by", "no answer from",
        "bad gateway at"};
    private final Random random;
    private int second;

    LogWriter(Random random) {
        this.random = random;
    }

    List<String> write(int count) {
        List<String> lines = new ArrayList<>();
        for (int i = 0; i < count; i++) {
            second += random.nextInt(3);
            lines.add(writeLine());
        }
        return lines;
    }

    private String writeLine() {
        StringBuilder line = new StringBuilder();
        line.append(clock(second)).append(' ');
        String user = USERS[random.nextInt(USERS.length)] + random.nextInt(50);
        int kind = random.nextInt(20);
        if (kind == 0) {
            line.append("ERROR ").append(user).append(" - ")
                .append(PROBLEMS[random.nextInt(PROBLEMS.length)])
                .append(" server-").append(random.nextInt(12));
        } else if (kind == 1) {
            line.append("WARN ").append(user).append(" - slow answer after ")
                .append(1000 + random.nextInt(4000)).append(" ms");
        } else {
            String page = PAGES[random.nextInt(PAGES.length)];
            if (page.equals("/product") || page.equals("/search")) {
                page = page + "?id=" + random.nextInt(500);
            }
            line.append(kind == 2 ? "DEBUG " : "INFO ").append(user).append(" - GET ").append(page)
                .append(" took ").append(5 + random.nextInt(300)).append(" ms");
        }
        return line.toString();
    }

    private static String clock(int second) {
        int hour = second / 3600 % 24;
        int minute = second / 60 % 60;
        return twoDigits(hour) + ":" + twoDigits(minute) + ":" + twoDigits(second % 60);
    }

    private static String twoDigits(int number) {
        return number < 10 ? "0" + number : String.valueOf(number);
    }
}

record LogEntry(int second, Level level, String user, String message) {
    static LogEntry parse(String line) {
        String[] parts = line.split(" ", 5);
        if (parts.length < 5 || !parts[3].equals("-")) {
            throw new IllegalArgumentException("Bad line: " + line);
        }
        String[] clock = parts[0].split(":");
        int second = Integer.parseInt(clock[0]) * 3600 + Integer.parseInt(clock[1]) * 60 + Integer.parseInt(clock[2]);
        return new LogEntry(second, Level.valueOf(parts[1]), parts[2], parts[4]);
    }

    boolean isRequest() {
        return message.startsWith("GET ");
    }

    /** The page without what comes after the question mark. */
    String page() {
        String path = message.substring(4, message.indexOf(' ', 4));
        int question = path.indexOf('?');
        return question < 0 ? path : path.substring(0, question);
    }

    int milliseconds() {
        int end = message.lastIndexOf(" ms");
        int start = message.lastIndexOf(' ', end - 1);
        return Integer.parseInt(message.substring(start + 1, end));
    }
}

class PageStatistics {
    private final String page;
    private final List<Integer> times = new ArrayList<>();
    private long total;

    PageStatistics(String page) {
        this.page = page;
    }

    String getPage() {
        return page;
    }

    void add(int milliseconds) {
        times.add(milliseconds);
        total += milliseconds;
    }

    int count() {
        return times.size();
    }

    double average() {
        return times.isEmpty() ? 0 : (double) total / times.size();
    }

    int percentile(int percent) {
        List<Integer> sorted = new ArrayList<>(times);
        Collections.sort(sorted);
        return sorted.get((sorted.size() - 1) * percent / 100);
    }
}

class Report {
    private final Map<Level, Integer> levels = new HashMap<>();
    private final Map<String, PageStatistics> pages = new TreeMap<>();
    private final Map<String, Integer> words = new HashMap<>();
    private final Map<String, Set<String>> usersByHour = new TreeMap<>();
    private final Map<String, List<LogEntry>> problemsByUser = new HashMap<>();

    void add(LogEntry entry) {
        levels.merge(entry.level(), 1, Integer::sum);
        String hour = String.valueOf(entry.second() / 3600);
        usersByHour.computeIfAbsent(hour, key -> new HashSet<>()).add(entry.user());
        if (entry.isRequest()) {
            pages.computeIfAbsent(entry.page(), PageStatistics::new).add(entry.milliseconds());
        }
        for (String word : entry.message().split(" ")) {
            String key = word.toLowerCase();
            words.put(key, words.getOrDefault(key, 0) + 1);
        }
        if (entry.level() == Level.ERROR || entry.level() == Level.WARN) {
            problemsByUser.computeIfAbsent(entry.user(), key -> new ArrayList<>()).add(entry);
        }
    }

    void print() {
        for (Level level : Level.values()) {
            System.out.println(level + ": " + levels.getOrDefault(level, 0));
        }
        for (PageStatistics statistics : pages.values()) {
            System.out.printf("%-10s %7d requests, %6.2f ms on average, 95%% within %d ms%n",
                    statistics.getPage(), statistics.count(), statistics.average(), statistics.percentile(95));
        }
        System.out.println("Words: " + words.size());
        List<Map.Entry<String, Integer>> byCount = new ArrayList<>(words.entrySet());
        byCount.sort(Map.Entry.<String, Integer>comparingByValue(Comparator.reverseOrder())
                .thenComparing(Map.Entry.comparingByKey()));
        for (Map.Entry<String, Integer> entry : byCount.subList(0, 12)) {
            System.out.println("  " + entry.getKey() + " " + entry.getValue());
        }
        for (Map.Entry<String, Set<String>> entry : usersByHour.entrySet()) {
            System.out.println("Hour " + entry.getKey() + ": " + entry.getValue().size() + " users");
        }
        List<String> worst = problemsByUser.keySet().stream()
                .sorted(Comparator.comparing((String user) -> -problemsByUser.get(user).size())
                        .thenComparing(Comparator.naturalOrder()))
                .limit(5)
                .collect(Collectors.toList());
        for (String user : worst) {
            List<LogEntry> problems = problemsByUser.get(user);
            LogEntry last = problems.get(problems.size() - 1);
            System.out.println(user + ": " + problems.size() + " problems, the last one: " + last.message());
        }
    }
}
