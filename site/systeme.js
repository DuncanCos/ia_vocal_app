// Propose directement le fichier du visiteur ; sans JavaScript, le bouton mène à la liste.
const agent = navigator.userAgent;
const [id, name] = /Windows/.test(agent) ? ["windows", "Windows"]
  : /Android/.test(agent) ? ["android", "Android"]
  : /Linux/.test(agent) ? ["linux", "Linux"] : [];
if (id) {
  const link = document.getElementById(id);
  const main = document.getElementById("principal");
  main.href = link.href;
  main.textContent = `Télécharger pour ${name}`;
  document.getElementById("autres").hidden = false;
  if (id !== "linux") link.closest("li").classList.add("yours");
}
