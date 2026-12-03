use laravel::console::Console;
use laravel::container::Inject;

use crate::quotes::Quotes;

/// List every inspirational quote the package ships.
#[laravel::console::command("inspire:list")]
pub async fn list_quotes(console: &mut Console, quotes: Inject<Quotes>) -> laravel::Result<()> {
    for quote in quotes.all() {
        console.line(quote);
    }
    Ok(())
}
