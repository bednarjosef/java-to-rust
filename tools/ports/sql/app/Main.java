package app;

import com.github.vertical_blank.sqlformatter.SqlFormatter;
import com.github.vertical_blank.sqlformatter.core.FormatConfig;
import com.github.vertical_blank.sqlformatter.languages.Dialect;
import java.util.Arrays;

/** Lays out SQL. */
public class Main {
    public static void main(String[] args) {
        System.out.println(SqlFormatter.format("SELECT a, b, count(*) AS n FROM t LEFT JOIN u ON t.id = u.id WHERE a > 1 AND b IN (1,2,3) OR c = 'x y' GROUP BY a, b HAVING count(*) > 2 ORDER BY n DESC LIMIT 10, 5;"));
        System.out.println(SqlFormatter.format("insert into customers (id, name) values (1, 'Ann'), (2, 'Bob'); -- done\ndelete from x where y is null"));
        System.out.println(SqlFormatter.of(Dialect.PostgreSql).format("select $1::text, case when a then 'b' else 'c' end from (select * from t where x between 1 and 2) as q",
            FormatConfig.builder().indent("    ").uppercase(true).build()));
        System.out.println(SqlFormatter.format("SELECT * FROM tbl WHERE foo = ? AND bar = ?", Arrays.asList("1", "'two'")));
        System.out.println(SqlFormatter.of(Dialect.MySql).format("CREATE TABLE `items` (id INT PRIMARY KEY, cost DECIMAL(10,2) NOT NULL) /* all\n of them */"));
    }
}
