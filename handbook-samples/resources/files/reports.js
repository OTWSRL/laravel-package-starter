// Called each time the page is shown, with the element that holds its HTML.
export default function (page) {
    const table = page.querySelector('.reports-years');
    const refresh = async () => {
        const answer = await fetch(table.dataset.from, { headers: { accept: 'application/json' } });
        if (!answer.ok) return;
        for (const [year, books] of await answer.json()) {
            const count = table.querySelector(`[data-year="${year}"]`);
            if (count) count.textContent = books;
        }
    };
    const timer = setInterval(refresh, 60_000);

    // Called when somebody goes to another page. The timer would go on there.
    return () => clearInterval(timer);
}
